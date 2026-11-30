//! Deterministic server-side race report and key-moments generator.
//!
//! Turns a race's classified results and recorded [`incident::Model`] rows into
//! a concise summary paragraph and chronological highlights list for the race
//! detail page (and future Discord/OG previews).

use std::{
    collections::{BTreeMap, HashMap},
    hash::BuildHasher,
};

use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;

use crate::models::{
    entry::EntryStatus,
    incident::{self, IncidentKind},
    stats::RaceResult,
};

const MAX_MOMENTS: usize = 12;
const COLLISION_DEDUP_SECS: f64 = 3.0;
const HEAVY_CONTACT_MPS: f32 = 12.0;
const NOTABLE_CONTACT_MPS: f32 = 5.0;

/// Structured narrative for a completed ZINC race.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RaceReport {
    /// Two to three sentences summarizing the race.
    pub summary: String,
    /// Chronological notable moments (contacts, yellows, penalties, fastest lap, retirements).
    pub moments: Vec<RaceMoment>,
}

/// One notable moment from a race.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RaceMoment {
    /// Lap number (from 1), if known.
    pub lap: Option<i32>,
    /// Category used for iconography and styling.
    pub kind: RaceMomentKind,
    /// Human-readable description of what happened.
    pub text: String,
}

/// Classification of a [`RaceMoment`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RaceMomentKind {
    Highlight,
    FastestLap,
    Contact,
    YellowFlag,
    Penalty,
    Retirement,
    Yield,
}

type OrderedMoment = (i32, u8, RaceMoment);

fn push_moment(
    moments: &mut Vec<OrderedMoment>,
    sort_lap: i32,
    order: u8,
    lap: Option<i32>,
    kind: RaceMomentKind,
    text: String,
) {
    moments.push((sort_lap, order, RaceMoment { lap, kind, text }));
}

/// Builds a [`RaceReport`] from a race's results, incidents, and driver display names.
pub fn build_race_report<S: BuildHasher>(
    results: &[RaceResult],
    incidents: &[incident::Model],
    names: &HashMap<i64, String, S>,
) -> RaceReport {
    let mut sentences: Vec<String> = Vec::new();
    let mut moments: Vec<OrderedMoment> = Vec::new();

    add_victory_sentences(results, names, &mut sentences);
    add_mover_and_fastest_lap(results, names, &mut sentences, &mut moments);
    add_incident_and_dnf_summary(results, incidents, names, &mut sentences, &mut moments);

    moments.sort_by_key(|(lap, order, _)| (*lap, *order));
    let moments = moments
        .into_iter()
        .take(MAX_MOMENTS)
        .map(|(_, _, m)| m)
        .collect();

    RaceReport {
        summary: sentences.join(" "),
        moments,
    }
}

fn name_of<S: BuildHasher>(names: &HashMap<i64, String, S>, id: i64) -> String {
    names
        .get(&id)
        .cloned()
        .unwrap_or_else(|| format!("Driver #{id}"))
}

enum Margin {
    Close(String),
    Dominant(String),
    Normal(String),
}

impl Margin {
    fn gap(&self) -> &str {
        match self {
            Self::Close(gap) | Self::Dominant(gap) | Self::Normal(gap) => gap,
        }
    }
}

fn classify_margin(winner: &RaceResult, runner_up: &RaceResult) -> Option<Margin> {
    if runner_up.status == EntryStatus::Dnf {
        return None;
    }
    let laps_down = winner.laps_done - runner_up.laps_done;
    if let Ok(down) = usize::try_from(laps_down)
        && down > 0
    {
        return Some(Margin::Dominant(plural(down, "lap", "laps")));
    }
    let gap_ms = runner_up.race_time_ms?.as_millis() - winner.race_time_ms?.as_millis();
    if gap_ms <= 0 {
        return None;
    }
    let centis = (gap_ms + 5) / 10;
    let gap = if centis < 6_000 {
        format!("{}.{:02}s", centis / 100, centis % 100)
    } else {
        let mins = centis / 6_000;
        let rem = centis % 6_000;
        format!("{mins}m {:02}.{:02}s", rem / 100, rem % 100)
    };
    Some(if gap_ms <= 1_500 {
        Margin::Close(gap)
    } else if gap_ms >= 10_000 {
        Margin::Dominant(gap)
    } else {
        Margin::Normal(gap)
    })
}

fn add_victory_sentences<S: BuildHasher>(
    results: &[RaceResult],
    names: &HashMap<i64, String, S>,
    sentences: &mut Vec<String>,
) {
    if results.len() == 1 {
        if let Some(sole) = results.first() {
            let lap_word = if sole.laps_done == 1 { "lap" } else { "laps" };
            sentences.push(format!(
                "{} completed a solo {}-{} run in the {}.",
                name_of(names, sole.player_id),
                sole.laps_done,
                lap_word,
                sole.vehicle_name
            ));
        }
        return;
    }

    let Some(win) = results.iter().find(|r| r.finish_position == Some(1)) else {
        return;
    };
    let runner_up = results.iter().find(|r| r.finish_position == Some(2));
    let win_name = name_of(names, win.player_id);
    let p2_name = runner_up.map(|p2| name_of(names, p2.player_id));
    let margin = runner_up.and_then(|p2| classify_margin(win, p2));

    let victory = match (win.grid_position, p2_name.as_deref(), margin.as_ref()) {
        (Some(1), Some(p2), Some(Margin::Close(gap))) => {
            format!("{win_name} held off {p2} from pole to win by {gap}.")
        }
        (Some(1), Some(p2), Some(Margin::Dominant(gap))) => {
            format!("{win_name} dominated from pole, winning by {gap} over {p2}.")
        }
        (Some(1), Some(p2), Some(Margin::Normal(gap))) => {
            format!("{win_name} converted pole into victory, finishing {gap} ahead of {p2}.")
        }
        (Some(grid), Some(p2), Some(m)) if grid > 1 => {
            format!(
                "{win_name} climbed from P{grid} on the grid to win by {} over {p2}.",
                m.gap()
            )
        }
        (Some(grid), Some(p2), None) if grid > 1 => {
            format!("{win_name} climbed from P{grid} on the grid to win ahead of {p2}.")
        }
        (_, Some(p2), Some(m)) => format!("{win_name} won by {} over {p2}.", m.gap()),
        (_, Some(p2), None) => format!("{win_name} took the win ahead of {p2}."),
        _ => format!("{win_name} won the race in the {}.", win.vehicle_name),
    };
    sentences.push(victory);

    let mut class_winners: BTreeMap<&str, &RaceResult> = BTreeMap::new();
    for row in results {
        if let (Some(cls), Some(1)) = (row.class.as_deref(), row.class_position) {
            class_winners.entry(cls).or_insert(row);
        }
    }
    if class_winners.len() > 1 {
        let others: Vec<String> = class_winners
            .into_iter()
            .filter(|(_, r)| r.player_id != win.player_id)
            .map(|(cls, r)| format!("{} took {cls}", name_of(names, r.player_id)))
            .collect();
        if !others.is_empty() {
            sentences.push(format!("In class action, {}.", join_list(&others)));
        }
    }
}

fn add_mover_and_fastest_lap<S: BuildHasher>(
    results: &[RaceResult],
    names: &HashMap<i64, String, S>,
    sentences: &mut Vec<String>,
    moments: &mut Vec<OrderedMoment>,
) {
    let winner = results.iter().find(|r| r.finish_position == Some(1));

    if results.len() > 1
        && let Some((mover, gain)) = results
            .iter()
            .filter_map(|r| {
                let gained = r.grid_position? - r.finish_position?;
                (gained >= 3).then_some((r, gained))
            })
            .max_by_key(|(r, gained)| (*gained, std::cmp::Reverse(r.finish_position)))
        && winner.is_none_or(|w| w.player_id != mover.player_id)
    {
        let grid = mover.grid_position.unwrap_or_default();
        let fin = mover.finish_position.unwrap_or_default();
        let text = format!(
            "{} was the biggest mover, gaining {gain} places from P{grid} to P{fin}.",
            name_of(names, mover.player_id)
        );
        sentences.push(text.clone());
        push_moment(
            moments,
            i32::MAX - 1,
            2,
            None,
            RaceMomentKind::Highlight,
            text,
        );
    }

    if let Some(fl) = results
        .iter()
        .filter(|r| r.best_lap_ms.is_some())
        .min_by_key(|r| {
            r.best_lap_ms.map_or(
                i64::MAX,
                lfsplanet_core::milliseconds::Milliseconds::as_millis,
            )
        })
        && let Some(ms) = fl.best_lap_ms
    {
        let lap_str = format_lap_time(ms.as_millis());
        let lap_num = fl.best_lap_number.map(i32::from);
        let fl_text = match lap_num {
            Some(n) => format!(
                "{} set the fastest lap at {lap_str} on lap {n}.",
                name_of(names, fl.player_id)
            ),
            None => format!(
                "{} set the fastest lap at {lap_str}.",
                name_of(names, fl.player_id)
            ),
        };
        if results.len() > 1 {
            sentences.push(fl_text.clone());
        }
        push_moment(
            moments,
            lap_num.unwrap_or(i32::MAX - 2),
            1,
            lap_num,
            RaceMomentKind::FastestLap,
            fl_text,
        );
    }
}

fn add_contact_moments<S: BuildHasher>(
    contacts: &[DedupedContact],
    names: &HashMap<i64, String, S>,
    moments: &mut Vec<OrderedMoment>,
) {
    for contact in contacts {
        let speed = contact.closing_speed.unwrap_or(0.0);
        if speed < NOTABLE_CONTACT_MPS && contacts.len() > 3 {
            continue;
        }
        let severity = if speed >= HEAVY_CONTACT_MPS {
            "Heavy contact"
        } else if speed >= NOTABLE_CONTACT_MPS {
            "Contact"
        } else {
            "Light contact"
        };
        let a = name_of(names, contact.driver_a);
        let text = match contact.driver_b {
            Some(b) => format!("{severity} between {a} and {}.", name_of(names, b)),
            None => format!("{severity} involving {a}."),
        };
        push_moment(
            moments,
            contact.lap.unwrap_or(0),
            0,
            contact.lap,
            RaceMomentKind::Contact,
            text,
        );
    }
}

fn add_dnf_moments<S: BuildHasher>(
    results: &[RaceResult],
    names: &HashMap<i64, String, S>,
    moments: &mut Vec<OrderedMoment>,
) -> usize {
    let mut dnf_count = 0usize;
    for dnf in results.iter().filter(|r| r.status == EntryStatus::Dnf) {
        dnf_count += 1;
        let lap_word = if dnf.laps_done == 1 { "lap" } else { "laps" };
        let text = if dnf.laps_done > 0 {
            format!(
                "{} retired after {} {lap_word}.",
                name_of(names, dnf.player_id),
                dnf.laps_done
            )
        } else {
            format!("{} retired on lap 1.", name_of(names, dnf.player_id))
        };
        let lap = dnf.laps_done.max(1);
        push_moment(moments, lap, 1, Some(lap), RaceMomentKind::Retirement, text);
    }
    dnf_count
}

fn add_incident_and_dnf_summary<S: BuildHasher>(
    results: &[RaceResult],
    incidents: &[incident::Model],
    names: &HashMap<i64, String, S>,
    sentences: &mut Vec<String>,
    moments: &mut Vec<OrderedMoment>,
) {
    let deduped_contacts = dedup_collisions(incidents);
    add_contact_moments(&deduped_contacts, names, moments);
    let mut yellow_count = 0usize;
    let mut penalty_count = 0usize;
    let mut yield_count = 0usize;

    for inc in incidents {
        match inc.kind {
            IncidentKind::YellowFlag => {
                yellow_count += 1;
                push_moment(
                    moments,
                    inc.lap.unwrap_or(0),
                    0,
                    inc.lap,
                    RaceMomentKind::YellowFlag,
                    format!(
                        "{} brought out a yellow flag.",
                        name_of(names, inc.player_id)
                    ),
                );
            }
            IncidentKind::Penalty => {
                penalty_count += 1;
                push_moment(
                    moments,
                    inc.lap.unwrap_or(0),
                    0,
                    inc.lap,
                    RaceMomentKind::Penalty,
                    format!("{} received a penalty.", name_of(names, inc.player_id)),
                );
            }
            IncidentKind::BlueFlagYield => yield_count += 1,
            IncidentKind::Collision
            | IncidentKind::BlueFlag
            | IncidentKind::ObjectHit
            | IncidentKind::TeleportToPits => {}
        }
    }

    let dnf_count = add_dnf_moments(results, names, moments);

    if results.len() > 1 {
        let parts: Vec<String> = [
            (deduped_contacts.len(), "contact", "contacts"),
            (yellow_count, "yellow flag", "yellow flags"),
            (penalty_count, "penalty", "penalties"),
            (dnf_count, "retirement", "retirements"),
        ]
        .into_iter()
        .filter(|(count, _, _)| *count > 0)
        .map(|(count, one, many)| plural(count, one, many))
        .collect();

        if parts.is_empty() {
            sentences.push("It was a clean race with no car-to-car incidents.".to_string());
        } else {
            sentences.push(format!("The race featured {}.", join_list(&parts)));
        }
    }

    if yield_count > 0 {
        push_moment(
            moments,
            i32::MAX,
            3,
            None,
            RaceMomentKind::Yield,
            format!(
                "{} cleanly observed under blue flags.",
                plural(yield_count, "yield", "yields")
            ),
        );
    }
}

struct DedupedContact {
    driver_a: i64,
    driver_b: Option<i64>,
    lap: Option<i32>,
    occurred_at: OffsetDateTime,
    closing_speed: Option<f32>,
}

fn dedup_collisions(incidents: &[incident::Model]) -> Vec<DedupedContact> {
    let mut out: Vec<DedupedContact> = Vec::new();
    for inc in incidents
        .iter()
        .filter(|i| i.kind == IncidentKind::Collision)
    {
        let (a, b) = match inc.other_player_id {
            Some(other) if other < inc.player_id => (other, Some(inc.player_id)),
            other => (inc.player_id, other),
        };
        let existing = out.iter_mut().rev().find(|prev| {
            prev.driver_a == a
                && prev.driver_b == b
                && (inc.occurred_at - prev.occurred_at).as_seconds_f64().abs()
                    <= COLLISION_DEDUP_SECS
        });
        if let Some(prev) = existing {
            prev.closing_speed = match (prev.closing_speed, inc.closing_speed) {
                (Some(x), Some(y)) => Some(x.max(y)),
                (x, y) => x.or(y),
            };
            if prev.lap.is_none() {
                prev.lap = inc.lap;
            }
        } else {
            out.push(DedupedContact {
                driver_a: a,
                driver_b: b,
                lap: inc.lap,
                occurred_at: inc.occurred_at,
                closing_speed: inc.closing_speed,
            });
        }
    }
    out
}

fn format_lap_time(ms: i64) -> String {
    let mins = ms / 60_000;
    let secs = (ms % 60_000) / 1000;
    let millis = ms % 1000;
    if mins > 0 {
        format!("{mins}:{secs:02}.{millis:03}")
    } else {
        format!("{secs}.{millis:03}")
    }
}

fn plural(count: usize, one: &str, many: &str) -> String {
    if count == 1 {
        format!("{count} {one}")
    } else {
        format!("{count} {many}")
    }
}

fn join_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [a] => a.clone(),
        [a, b] => format!("{a} and {b}"),
        [rest @ .., last] => format!("{}, and {last}", rest.join(", ")),
    }
}
