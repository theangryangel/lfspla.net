//! Synthetic ZINC races between demo drivers, written through ZINC's own writer
//! so they land exactly as a real race would.
//!
//! When seeded `zinc_combo` rows exist in the database, demo races draw from
//! those real combos (recording `combo_id`, `zinc_vehicle_id`, `class`,
//! `class_position`, and class podium bonuses). Otherwise it falls back to a
//! built-in list so unit tests work without a database.

use std::{
    collections::{BTreeSet, HashMap},
    time::Duration,
};

use anyhow::ensure;
use insim::core::{track::Track, vehicle::Vehicle};
use rand::{RngExt, seq::SliceRandom};
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};
use time::OffsetDateTime;

use crate::{
    models::{
        combo, combo_class, combo_vehicle, entry::EntryStatus, incident::IncidentKind,
        track as zinc_track, vehicle as zinc_vehicle, vehicle_class_vehicle,
    },
    race_length::RaceLength,
    safety::{SafetyMode, ScoringEntry, ScoringIncident, compute_race_delta},
    services::record::{DriverName, EntryRecord, IncidentRecord, RaceRecord, Writer},
};

/// Fallback layouts when no seeded `zinc_combo` rows are present.
const LAYOUTS: [&str; 3] = ["ZINC chicanes", "ZINC short", "ZINC reverse loop"];

/// Fallback combos when no seeded `zinc_combo` rows are present.
const FALLBACK_COMBOS: [(Track, Vehicle, u64); 6] = [
    (Track::Bl1, Vehicle::Xrg, 92_000),
    (Track::Bl1, Vehicle::Fxo, 88_000),
    (Track::So1, Vehicle::Xfg, 75_000),
    (Track::As1, Vehicle::Uf1, 68_000),
    (Track::Fe1, Vehicle::Xrt, 64_000),
    (Track::Ky1, Vehicle::Fzr, 58_000),
];

const MIN_CLASS_STARTERS: usize = 2;
const CLASS_BONUS_POINTS: [u32; 3] = [3, 2, 1];

/// A demo player supplied by the caller for synthetic ZINC races.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DemoDriver {
    pub username: String,
    pub display_name: String,
}

struct Driver {
    username: String,
    name: String,
    /// Lap pace multiplier (thousandths).
    pace: u64,
}

#[derive(Clone)]
struct DemoComboVehicle {
    zinc_vehicle_id: Option<i64>,
    vehicle: Vehicle,
    class: Option<String>,
    /// Multiplier (thousandths) relative to the fastest class on the combo.
    class_pace: u64,
}

#[derive(Clone)]
struct DemoCombo {
    combo_id: Option<String>,
    track: Track,
    layout: Option<String>,
    laps: u16,
    baseline_ms: u64,
    vehicles: Vec<DemoComboVehicle>,
}

/// Writes `count` synthetic races between `drivers`.
pub async fn populate(
    database: &DatabaseConnection,
    rng: &mut impl RngExt,
    drivers: &[DemoDriver],
    count: u32,
    now: OffsetDateTime,
) -> anyhow::Result<()> {
    ensure!(
        !drivers.is_empty(),
        "there are no demo players to race: run demo without --zinc-only first"
    );
    let drivers: Vec<Driver> = drivers
        .iter()
        .map(|driver| Driver {
            username: driver.username.clone(),
            name: driver.display_name.clone(),
            pace: rng.random_range(1000..1500),
        })
        .collect();
    let combos = load_seeded_combos(database).await?;
    let mut writer = Writer::new(database.clone());
    let generated = generate_races(rng, drivers, &combos, count, now);
    for race in generated {
        writer.write_race(race).await?;
    }
    Ok(())
}

async fn load_seeded_combos(database: &DatabaseConnection) -> anyhow::Result<Vec<DemoCombo>> {
    let combos = combo::Entity::find()
        .filter(combo::Column::Enabled.eq(true))
        .all(database)
        .await?;
    if combos.is_empty() {
        return Ok(Vec::new());
    }
    let tracks: HashMap<String, zinc_track::Model> = zinc_track::Entity::find()
        .all(database)
        .await?
        .into_iter()
        .map(|t| (t.id.clone(), t))
        .collect();
    let vehicles: HashMap<i64, zinc_vehicle::Model> = zinc_vehicle::Entity::find()
        .filter(zinc_vehicle::Column::Active.eq(true))
        .all(database)
        .await?
        .into_iter()
        .map(|v| (v.id, v))
        .collect();
    let memberships = vehicle_class_vehicle::Entity::find().all(database).await?;
    let mut members_by_class: HashMap<String, Vec<i64>> = HashMap::new();
    for m in memberships {
        members_by_class
            .entry(m.class_name)
            .or_default()
            .push(m.zinc_vehicle_id);
    }
    let combo_classes = combo_class::Entity::find().all(database).await?;
    let combo_vehicles = combo_vehicle::Entity::find().all(database).await?;

    let mut by_combo: HashMap<String, Vec<(zinc_vehicle::Model, Option<String>)>> = HashMap::new();
    for cc in combo_classes {
        if let Some(member_ids) = members_by_class.get(&cc.class_name) {
            for &zv_id in member_ids {
                if let Some(zv) = vehicles.get(&zv_id).cloned() {
                    by_combo
                        .entry(cc.combo_id.clone())
                        .or_default()
                        .push((zv, Some(cc.class_name.clone())));
                }
            }
        }
    }
    for entry in combo_vehicles {
        if let Some(zv) = vehicles.get(&entry.zinc_vehicle_id).cloned() {
            by_combo
                .entry(entry.combo_id)
                .or_default()
                .push((zv, entry.class_name));
        }
    }

    let mut result = Vec::new();
    for row in combos {
        let Some(track) = tracks.get(&row.zinc_track_id) else {
            continue;
        };
        let Some(entries) = by_combo.remove(&row.id) else {
            continue;
        };
        // Order distinct class names alphabetically so e.g. faster classes sit
        // ahead of slower ones.
        let class_order: Vec<String> = entries
            .iter()
            .filter_map(|(_, class)| class.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let demo_vehicles: Vec<DemoComboVehicle> = entries
            .into_iter()
            .map(|(zv, class)| {
                let tier = class
                    .as_ref()
                    .and_then(|c| class_order.iter().position(|other| other == c))
                    .unwrap_or(0);
                DemoComboVehicle {
                    zinc_vehicle_id: Some(zv.id),
                    vehicle: zv.vehicle_id.0,
                    class,
                    class_pace: 1000 + u64::try_from(tier).unwrap_or(0) * 55,
                }
            })
            .collect();
        let laps = match RaceLength::from_columns(&row.race_length_kind, Some(row.race_length)) {
            Some(RaceLength::Laps(laps)) => laps.clamp(3, 12),
            _ => 5,
        };
        result.push(DemoCombo {
            combo_id: Some(row.id),
            track: track.track_id.0,
            layout: track.layout.clone(),
            laps,
            baseline_ms: 75_000,
            vehicles: demo_vehicles,
        });
    }
    Ok(result)
}

fn fallback_combo(rng: &mut impl RngExt) -> DemoCombo {
    let (track, vehicle, baseline) = FALLBACK_COMBOS[rng.random_range(0..FALLBACK_COMBOS.len())];
    let (layout, baseline_ms) = if rng.random_range(0..3) == 0 {
        let layout = LAYOUTS[rng.random_range(0..LAYOUTS.len())];
        (
            Some(layout.to_owned()),
            baseline * rng.random_range(80..120) / 100,
        )
    } else {
        (None, baseline)
    };
    DemoCombo {
        combo_id: None,
        track,
        layout,
        laps: rng.random_range(3..=8),
        baseline_ms,
        vehicles: vec![DemoComboVehicle {
            zinc_vehicle_id: None,
            vehicle,
            class: None,
            class_pace: 1000,
        }],
    }
}

fn generate_races(
    rng: &mut impl RngExt,
    mut drivers: Vec<Driver>,
    combos: &[DemoCombo],
    count: u32,
    now: OffsetDateTime,
) -> Vec<RaceRecord> {
    drivers.shuffle(rng);
    drivers.truncate(40);
    let regulars = drivers.len();
    let field_range = if combos.is_empty() { 4..=16 } else { 6..=18 };
    let mut races: Vec<RaceRecord> = (0..count)
        .map(|_| {
            let field = rng.random_range(field_range.clone()).min(regulars);
            let mut entrants: Vec<&Driver> = drivers.iter().collect();
            entrants.shuffle(rng);
            entrants.truncate(field);
            let ended_at = now - time::Duration::seconds(rng.random_range(0..30 * 86_400));
            if combos.is_empty() {
                let combo = fallback_combo(rng);
                race(rng, &entrants, &combo, ended_at)
            } else {
                let combo = &combos[rng.random_range(0..combos.len())];
                race(rng, &entrants, combo, ended_at)
            }
        })
        .collect();
    races.sort_by_key(|race| race.started_at);
    races
}

#[allow(clippy::too_many_lines)]
fn race(
    rng: &mut impl RngExt,
    drivers: &[&Driver],
    combo: &DemoCombo,
    ended_at: OffsetDateTime,
) -> RaceRecord {
    let mut runners: Vec<_> = drivers
        .iter()
        .enumerate()
        .map(|(grid, profile)| {
            let choice = &combo.vehicles[rng.random_range(0..combo.vehicles.len())];
            let pace = profile.pace + rng.random_range(0..60);
            let best = combo.baseline_ms * choice.class_pace / 1000 * pace / 1000;
            let lap_times: Vec<u64> = (0..combo.laps)
                .map(|_| best + rng.random_range(0..2_500))
                .collect();
            let retired = rng.random_range(0..8) == 0;
            (*profile, choice, grid, best, lap_times, retired)
        })
        .collect();
    // ZINC only records a race someone finished.
    if runners.iter().all(|runner| runner.5) {
        runners[0].5 = false;
    }
    let leader = runners
        .iter()
        .filter(|runner| !runner.5)
        .map(|runner| runner.4.iter().sum::<u64>())
        .min()
        .unwrap_or(0);
    let mut runners: Vec<_> = runners
        .into_iter()
        .map(|(profile, choice, grid, best, lap_times, retired)| {
            let mut elapsed = 0;
            let mut completed = 0;
            for lap in &lap_times {
                elapsed += lap;
                completed += 1;
                if elapsed >= leader {
                    break;
                }
            }
            (profile, choice, grid, best, elapsed, completed, retired)
        })
        .collect();
    runners.sort_by_key(|(_, _, _, _, total, completed, retired)| {
        (*retired, std::cmp::Reverse(*completed), *total)
    });
    let name = |profile: &Driver| DriverName {
        uname: profile.username.clone(),
        pname: profile.name.clone(),
    };
    let mut entries: Vec<EntryRecord> = runners
        .iter()
        .enumerate()
        .map(
            |(position, (profile, choice, grid, best, total, completed, retired))| {
                let laps_done = if *retired {
                    rng.random_range(0..*completed)
                } else {
                    *completed
                };
                EntryRecord {
                    driver: name(profile),
                    vehicle: choice.vehicle,
                    zinc_vehicle_id: choice.zinc_vehicle_id,
                    class: choice.class.clone(),
                    class_position: None,
                    grid_position: u8::try_from(grid + 1).ok(),
                    status: if *retired {
                        EntryStatus::Dnf
                    } else {
                        EntryStatus::Finished
                    },
                    finish_position: (!retired)
                        .then(|| u8::try_from(position + 1).ok())
                        .flatten(),
                    confirm: None,
                    race_time: (!retired).then(|| Duration::from_millis(*total)),
                    best_lap: (laps_done > 0).then(|| Duration::from_millis(*best)),
                    best_lap_number: (laps_done > 0).then(|| rng.random_range(1..=laps_done)),
                    laps_done,
                    pit_stops: 0,
                    points: u32::from(!retired),
                    safety_delta: 0,
                }
            },
        )
        .collect();

    // Assign class_position and class/podium bonus points matching ZINC's rules.
    let mut starters_by_group: HashMap<Option<String>, usize> = HashMap::new();
    for entry in &entries {
        *starters_by_group.entry(entry.class.clone()).or_default() += 1;
    }
    let mut next_pos: HashMap<Option<String>, u8> = HashMap::new();
    for entry in &mut entries {
        if entry.finish_position.is_none() {
            continue;
        }
        let pos = next_pos.entry(entry.class.clone()).or_insert(0);
        *pos = pos.saturating_add(1);
        if entry.class.is_some() {
            entry.class_position = Some(*pos);
        }
        let starters = starters_by_group.get(&entry.class).copied().unwrap_or(0);
        if starters >= MIN_CLASS_STARTERS
            && let Some(&bonus) = pos
                .checked_sub(1)
                .and_then(|idx| CLASS_BONUS_POINTS.get(usize::from(idx)))
        {
            entry.points = entry.points.saturating_add(bonus);
        }
    }

    let started_at = ended_at
        - time::Duration::milliseconds(
            i64::try_from(runners.iter().map(|runner| runner.4).max().unwrap_or(0)).unwrap_or(0),
        );
    let incidents: Vec<IncidentRecord> = (0..rng.random_range(0..4))
        .map(|_| {
            let driver = drivers[rng.random_range(0..drivers.len())];
            let other = drivers[rng.random_range(0..drivers.len())];
            let kind = [
                IncidentKind::Collision,
                IncidentKind::YellowFlag,
                IncidentKind::ObjectHit,
            ][rng.random_range(0..3)];
            IncidentRecord {
                driver: name(driver),
                other: (kind == IncidentKind::Collision && other.username != driver.username)
                    .then(|| name(other)),
                kind,
                lap: Some(rng.random_range(1..=combo.laps)),
                at: started_at,
                closing_speed: (kind == IncidentKind::Collision)
                    .then(|| rng.random_range(2.0..25.0)),
                detail: None,
            }
        })
        .collect();
    let safety_mode = SafetyMode::Standard;
    let human_starters = entries.len();
    for entry in &mut entries {
        let driver_incidents = incidents
            .iter()
            .filter(|inc| inc.driver.uname.eq_ignore_ascii_case(&entry.driver.uname))
            .map(|inc| ScoringIncident {
                kind: inc.kind,
                lap: inc.lap,
                closing_speed: inc.closing_speed,
                other: inc.other.as_ref().map(|d| d.uname.to_lowercase()),
                occurred_at: Some(inc.at),
            })
            .collect();
        entry.safety_delta = compute_race_delta(
            safety_mode,
            human_starters,
            &ScoringEntry {
                status: entry.status,
                confirm: entry.confirm,
                laps_done: entry.laps_done,
                race_time: entry.race_time,
                best_lap: entry.best_lap,
                incidents: driver_incidents,
            },
        );
    }
    RaceRecord {
        upvotes: 0,
        downvotes: 0,
        combo_id: combo.combo_id.clone(),
        track: combo.track,
        layout: combo.layout.clone(),
        length: RaceLength::Laps(combo.laps),
        safety_mode,
        replay_key: None,
        started_at,
        ended_at,
        entries,
        incidents,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::{SeedableRng, rngs::StdRng};

    fn sample_drivers(count: usize) -> Vec<Driver> {
        (0..count)
            .map(|i| Driver {
                username: format!("driver{i}"),
                name: format!("Driver {i}"),
                pace: 1000 + u64::try_from(i).unwrap_or(0) * 20,
            })
            .collect()
    }

    #[test]
    fn generate_races_sorts_by_start_and_has_finisher() {
        let mut rng = StdRng::seed_from_u64(123);
        let now = OffsetDateTime::UNIX_EPOCH + time::Duration::days(60);
        let races = generate_races(&mut rng, sample_drivers(12), &[], 10, now);
        assert_eq!(races.len(), 10);
        assert!(races.windows(2).all(|w| w[0].started_at <= w[1].started_at));
        for race in &races {
            assert!(
                race.entries
                    .iter()
                    .any(|entry| entry.status == EntryStatus::Finished),
                "every generated race must have at least one finisher"
            );
        }
    }

    #[test]
    fn multiclass_race_assigns_class_positions_and_bonuses() {
        let mut rng = StdRng::seed_from_u64(99);
        let now = OffsetDateTime::UNIX_EPOCH + time::Duration::days(60);
        let combo = DemoCombo {
            combo_id: Some("gt-saloon".into()),
            track: Track::Bl1,
            layout: None,
            laps: 4,
            baseline_ms: 80_000,
            vehicles: vec![
                DemoComboVehicle {
                    zinc_vehicle_id: Some(1),
                    vehicle: Vehicle::Fzr,
                    class: Some("GT".into()),
                    class_pace: 1000,
                },
                DemoComboVehicle {
                    zinc_vehicle_id: Some(2),
                    vehicle: Vehicle::Xrg,
                    class: Some("Saloon".into()),
                    class_pace: 1055,
                },
            ],
        };
        let races = generate_races(&mut rng, sample_drivers(16), &[combo], 5, now);
        assert_eq!(races.len(), 5);
        for race in &races {
            assert_eq!(race.combo_id.as_deref(), Some("gt-saloon"));
            for entry in &race.entries {
                if entry.finish_position.is_some() {
                    assert!(entry.class_position.is_some());
                } else {
                    assert!(entry.class_position.is_none());
                }
            }
        }
    }
}
