//! Airio/iRacing-inspired Safety Rating (SR) for ZINC races.
//!
//! Scale is `0.00` to `4.99` stored in hundredths (`0..=499`), starting at
//! `2.50` (`250`, neutral). Each race computes a per-driver `safety_delta`
//! according to the active [`SafetyMode`] (`standard`, `relaxed`, or
//! `suspended`), and the driver's rating is clamped to `0..=499` after each
//! race so hitting the floor or ceiling never accumulates hidden debt.
//!
//! Full rules, tables, and YAML examples are documented in
//! `docs/zinc/safety-rating.md`.

use std::{collections::HashSet, time::Duration};

use insim::insim::RaceConfirmFlags;
use sea_orm::entity::prelude::{DeriveActiveEnum, EnumIter};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;

use crate::models::{entry::EntryStatus, incident::IncidentKind};

const SAFETY_MIN: i16 = 0;
const SAFETY_MAX: i16 = 499;
/// Starting / neutral safety rating in hundredths (`2.50`).
pub const SAFETY_NEUTRAL: i16 = 250;

/// Window within which repeated `IS_CON` packets between the same car pair are
/// merged into a single contact incident (keeping peak closing speed).
pub const CONTACT_MERGE_WINDOW: Duration = Duration::from_millis(2_500);

/// Closing speed thresholds (m/s) for contact severity classification and scoring.
pub const CONTACT_LIGHT_MPS: f32 = 1.5;
const CONTACT_RELAXED_MIN_MPS: f32 = 3.5;
pub const CONTACT_HEAVY_MPS: f32 = 5.0;
const CONTACT_SEVERE_MPS: f32 = 12.0;
const DEFAULT_CLOSING_SPEED_MPS: f32 = 4.0;

const MIN_RACE_DELTA: i16 = -100;
const MAX_RACE_DELTA: i16 = 50;
const CLEAN_MINUTE_GAIN: f64 = 4.0;
const MAX_CLEAN_TIME_GAIN: f64 = 30.0;
const FALLBACK_LAP_SECS: f64 = 60.0;
const CLEAN_FINISH_BONUS: i32 = 12;
const BLUE_FLAG_YIELD_BONUS: i32 = 3;
const MAX_BLUE_FLAG_YIELD_BONUS: i32 = 9;

/// Flags that disqualify a classified finish from clean-finish credit.
pub(crate) const DISQUALIFIED: RaceConfirmFlags = RaceConfirmFlags::PENALTY_DT
    .union(RaceConfirmFlags::PENALTY_SG)
    .union(RaceConfirmFlags::DID_NOT_PIT);

/// Per-track / per-combo safety rating policy.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    Hash,
    Deserialize,
    Serialize,
    EnumIter,
    DeriveActiveEnum,
    ToSchema,
)]
#[serde(rename_all = "snake_case")]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub enum SafetyMode {
    /// Full safety rating rules.
    #[default]
    #[sea_orm(string_value = "standard")]
    Standard,
    /// Relaxed contact rules (e.g. RallyX or tight ovals): light rubbing is
    /// ignored and heavier contact / yellow flag penalties are halved.
    #[sea_orm(string_value = "relaxed")]
    Relaxed,
    /// Safety rating is suspended (e.g. bump-and-jump or fun events):
    /// incidents are still logged, but no safety rating is gained or lost.
    #[sea_orm(string_value = "suspended")]
    Suspended,
}

impl SafetyMode {
    /// Per-race incident point cap (`x`), or `None` when suspended.
    #[must_use]
    pub fn incident_cap(self) -> Option<u8> {
        match self {
            Self::Standard => Some(17),
            Self::Relaxed => Some(25),
            Self::Suspended => None,
        }
    }

    /// Per-race incident point warning threshold, or `None` when suspended.
    #[must_use]
    pub fn incident_warning(self) -> Option<u8> {
        match self {
            Self::Standard => Some(12),
            Self::Relaxed => Some(18),
            Self::Suspended => None,
        }
    }
}

fn clamp_rating(hundredths: i32) -> i16 {
    let clamped = hundredths.clamp(i32::from(SAFETY_MIN), i32::from(SAFETY_MAX));
    i16::try_from(clamped).unwrap_or(SAFETY_NEUTRAL)
}

/// Apply `delta` to `current`, clamping to `0..=499`.
#[must_use]
pub fn apply_delta(current: i16, delta: i16) -> i16 {
    clamp_rating(i32::from(current) + i32::from(delta))
}

/// Convert hundredths (`0..=499`) to a two-decimal float (`0.00..=4.99`).
#[must_use]
pub fn hundredths_to_f64(hundredths: i16) -> f64 {
    f64::from(hundredths) / 100.0
}

/// Convert an API/YAML float (`0.00..=4.99`) to validated hundredths (`0..=499`).
pub fn f64_to_hundredths(value: f64) -> Result<i16, String> {
    if !value.is_finite() {
        return Err("safety rating must be finite".into());
    }
    let scaled = (value * 100.0).round();
    if !(f64::from(SAFETY_MIN)..=f64::from(SAFETY_MAX)).contains(&scaled) {
        return Err(format!(
            "safety rating {value} is out of range (expected 0.00 to 4.99)"
        ));
    }
    #[allow(clippy::cast_possible_truncation)]
    Ok(scaled as i16)
}

/// Format a safety rating in hundredths as `"2.50"`.
#[must_use]
pub fn format_rating(hundredths: i16) -> String {
    let clamped = clamp_rating(i32::from(hundredths));
    format!("{}.{:02}", clamped / 100, clamped % 100)
}

/// Format a signed safety delta in hundredths as `"+0.18"`, `"-0.25"`, or `"0.00"`.
#[must_use]
pub fn format_delta(delta: i16) -> String {
    let sign = match delta.cmp(&0) {
        std::cmp::Ordering::Greater => "+",
        std::cmp::Ordering::Less => "-",
        std::cmp::Ordering::Equal => "",
    };
    let abs = delta.unsigned_abs();
    format!("{sign}{}.{:02}", abs / 100, abs % 100)
}

/// Live in-race incident points (`x`) for a single incident.
#[must_use]
pub fn incident_points(mode: SafetyMode, kind: IncidentKind, closing_speed: Option<f32>) -> u8 {
    if mode == SafetyMode::Suspended {
        return 0;
    }
    let relaxed = mode == SafetyMode::Relaxed;
    match kind {
        IncidentKind::Collision => {
            let speed = closing_speed.unwrap_or(DEFAULT_CLOSING_SPEED_MPS).max(0.0);
            if relaxed {
                if speed < CONTACT_RELAXED_MIN_MPS {
                    0
                } else if speed < CONTACT_HEAVY_MPS {
                    1
                } else {
                    2
                }
            } else if speed < CONTACT_LIGHT_MPS {
                1
            } else if speed < CONTACT_HEAVY_MPS {
                2
            } else {
                4
            }
        }
        IncidentKind::YellowFlag => {
            if relaxed {
                1
            } else {
                2
            }
        }
        IncidentKind::Penalty => 4,
        IncidentKind::TeleportToPits => 1,
        IncidentKind::ObjectHit | IncidentKind::BlueFlag | IncidentKind::BlueFlagYield => 0,
    }
}

/// Short human-readable label for a live in-race incident chat notice.
#[must_use]
pub fn incident_label(kind: IncidentKind, closing_speed: Option<f32>) -> &'static str {
    match kind {
        IncidentKind::Collision => {
            let speed = closing_speed.unwrap_or(DEFAULT_CLOSING_SPEED_MPS);
            if speed < CONTACT_LIGHT_MPS {
                "light contact"
            } else if speed < CONTACT_HEAVY_MPS {
                "contact"
            } else {
                "heavy contact"
            }
        }
        IncidentKind::YellowFlag => "yellow flag",
        IncidentKind::Penalty => "penalty",
        IncidentKind::TeleportToPits => "teleport to pits",
        IncidentKind::ObjectHit => "object hit",
        IncidentKind::BlueFlag => "blue flag",
        IncidentKind::BlueFlagYield => "clean blue flag yield",
    }
}

/// One incident belonging to a driver during a race, projected for safety scoring.
#[derive(Debug, Clone)]
pub struct ScoringIncident {
    pub kind: IncidentKind,
    pub lap: Option<u16>,
    pub closing_speed: Option<f32>,
    /// Other driver's lower-case username (when known), used for contact merging.
    pub other: Option<String>,
    /// Timestamp of the incident, used for contact cooldown merging.
    pub occurred_at: Option<OffsetDateTime>,
}

/// Summary of one driver's race, used to compute their `safety_delta`.
#[derive(Debug, Clone)]
pub struct ScoringEntry {
    pub status: EntryStatus,
    pub confirm: Option<RaceConfirmFlags>,
    pub laps_done: u16,
    pub race_time: Option<Duration>,
    pub best_lap: Option<Duration>,
    pub incidents: Vec<ScoringIncident>,
}

/// Compute one driver's safety delta (in hundredths) for a race.
#[must_use]
pub fn compute_race_delta(mode: SafetyMode, human_starters: usize, entry: &ScoringEntry) -> i16 {
    if mode == SafetyMode::Suspended {
        return 0;
    }

    let mut penalty: i32 = 0;
    let mut dirty_laps: HashSet<u16> = HashSet::new();
    let mut had_negative_incident = false;
    let mut blue_flag_yields: i32 = 0;

    let mut record_penalty = |hit: i32, lap: Option<u16>| {
        if hit > 0 {
            penalty += hit;
            had_negative_incident = true;
            if let Some(lap) = lap {
                let _ = dirty_laps.insert(lap);
            }
        }
    };

    for (lap, speed) in merge_collisions(&entry.incidents) {
        record_penalty(collision_penalty(mode, speed), lap);
    }

    for incident in &entry.incidents {
        match incident.kind {
            IncidentKind::YellowFlag => {
                if human_starters >= 2 {
                    let hit = if mode == SafetyMode::Relaxed { 3 } else { 6 };
                    record_penalty(hit, incident.lap);
                }
            }
            IncidentKind::Penalty => record_penalty(15, incident.lap),
            IncidentKind::TeleportToPits => record_penalty(5, incident.lap),
            IncidentKind::BlueFlagYield => blue_flag_yields += 1,
            // Collisions are scored via `merge_collisions` above; object hits
            // (custom layouts) and raw blue-flag impressions are logged without
            // directly penalising safety rating.
            IncidentKind::Collision | IncidentKind::ObjectHit | IncidentKind::BlueFlag => {}
        }
    }

    // Mid-race DNF / disconnect penalty in multiplayer races.
    if entry.status == EntryStatus::Dnf && human_starters >= 2 {
        penalty += if had_negative_incident { 15 } else { 3 };
    }

    // Solo races offer a reduced recovery route; populated multiplayer races
    // reward clean driving more.
    let scale = gain_scale(human_starters);
    let raw_gain = if scale > 0.0 {
        let clean_finish = entry.status == EntryStatus::Finished
            && entry.laps_done >= 1
            && !had_negative_incident
            && !entry
                .confirm
                .is_some_and(|flags| flags.intersects(DISQUALIFIED));
        let finish_gain = if clean_finish {
            f64::from(CLEAN_FINISH_BONUS)
        } else {
            0.0
        };
        let yield_gain = f64::from(
            blue_flag_yields
                .saturating_mul(BLUE_FLAG_YIELD_BONUS)
                .min(MAX_BLUE_FLAG_YIELD_BONUS),
        );
        #[allow(clippy::cast_possible_truncation)]
        {
            ((clean_driving_gain(entry, &dirty_laps) + finish_gain + yield_gain) * scale).round()
                as i32
        }
    } else {
        0
    };

    let delta = (raw_gain - penalty).clamp(i32::from(MIN_RACE_DELTA), i32::from(MAX_RACE_DELTA));
    i16::try_from(delta).unwrap_or(0)
}

/// Merge rapid `Collision` incidents against the same `other` within
/// [`CONTACT_MERGE_WINDOW`], retaining the peak closing speed for each cluster.
fn merge_collisions(incidents: &[ScoringIncident]) -> Vec<(Option<u16>, f32)> {
    struct Cluster<'a> {
        other: Option<&'a str>,
        lap: Option<u16>,
        last_at: Option<OffsetDateTime>,
        peak_speed: f32,
    }

    let mut collisions: Vec<&ScoringIncident> = incidents
        .iter()
        .filter(|inc| inc.kind == IncidentKind::Collision)
        .collect();
    collisions.sort_by_key(|inc| inc.occurred_at);

    let window_secs = CONTACT_MERGE_WINDOW.as_secs_f64();
    let mut clusters: Vec<Cluster<'_>> = Vec::new();
    for inc in collisions {
        let speed = inc
            .closing_speed
            .unwrap_or(DEFAULT_CLOSING_SPEED_MPS)
            .max(0.0);
        let other = inc.other.as_deref();
        let merged = inc.occurred_at.and_then(|at| {
            clusters.iter_mut().rev().find(|cluster| {
                cluster.other == other
                    && cluster.last_at.is_some_and(|prev| {
                        let diff = (at - prev).as_seconds_f64();
                        (0.0..=window_secs).contains(&diff)
                    })
            })
        });
        if let Some(cluster) = merged {
            cluster.peak_speed = cluster.peak_speed.max(speed);
            cluster.last_at = inc.occurred_at;
        } else {
            clusters.push(Cluster {
                other,
                lap: inc.lap,
                last_at: inc.occurred_at,
                peak_speed: speed,
            });
        }
    }

    clusters
        .into_iter()
        .map(|cluster| (cluster.lap, cluster.peak_speed))
        .collect()
}

/// Time-weighted clean driving credit before grid-size scaling.
fn clean_driving_gain(entry: &ScoringEntry, dirty_laps: &HashSet<u16>) -> f64 {
    if entry.laps_done == 0 {
        return 0.0;
    }
    let dirty_completed = dirty_laps
        .iter()
        .filter(|&&lap| lap >= 1 && lap <= entry.laps_done)
        .count();
    let clean_laps = usize::from(entry.laps_done).saturating_sub(dirty_completed);
    if clean_laps == 0 {
        return 0.0;
    }
    #[allow(clippy::cast_precision_loss)]
    let clean_ratio = clean_laps as f64 / f64::from(entry.laps_done);
    let driving_secs = entry
        .race_time
        .filter(|d| !d.is_zero())
        .map(|d| d.as_secs_f64())
        .or_else(|| {
            entry
                .best_lap
                .filter(|d| !d.is_zero())
                .map(|d| d.as_secs_f64() * f64::from(entry.laps_done))
        })
        .unwrap_or_else(|| FALLBACK_LAP_SECS * f64::from(entry.laps_done));
    let clean_minutes = (driving_secs / 60.0) * clean_ratio;
    (clean_minutes * CLEAN_MINUTE_GAIN).min(MAX_CLEAN_TIME_GAIN)
}

fn collision_penalty(mode: SafetyMode, closing_speed_mps: f32) -> i32 {
    if mode == SafetyMode::Suspended
        || (mode == SafetyMode::Relaxed && closing_speed_mps < CONTACT_RELAXED_MIN_MPS)
    {
        return 0;
    }
    let base = if closing_speed_mps < CONTACT_LIGHT_MPS {
        3
    } else if closing_speed_mps < CONTACT_HEAVY_MPS {
        8
    } else if closing_speed_mps < CONTACT_SEVERE_MPS {
        16
    } else {
        28
    };
    if mode == SafetyMode::Relaxed {
        base / 2
    } else {
        base
    }
}

fn gain_scale(human_starters: usize) -> f64 {
    match human_starters {
        0 => 0.0,
        1 => 0.25,
        2 => 0.5,
        3 | 4 => 0.75,
        5..=8 => 1.0,
        _ => 1.25,
    }
}

#[cfg(test)]
mod tests;
