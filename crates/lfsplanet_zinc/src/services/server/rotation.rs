//! Database-backed combo rotation with in-memory bag shuffling.
//!
//! Each `next` queries rotatable `zinc_combo` rows (`weight > 0`, joined with `zinc_track`,
//! `track`, and `zinc_vehicle`) from PostgreSQL so newly seeded, edited, or
//! disabled combos take effect on the next rotation without restarting ZINC.
//! An in-memory bag tracks which combos have already played in the current pass
//! so every combo runs once before any repeats, and a new pass never opens with
//! the combo that just finished.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};

use anyhow::{Context, anyhow, ensure};
use futures::{FutureExt, future::BoxFuture};
use insim::core::vehicle::Vehicle;
use insim_extra::{
    kitcar::director::{Combo, ComboVehicle, Handicap, Rotation, RotationError},
    world::World,
};
use lfsplanet_core::{models as core_models, track_id::TrackId};
use rand::RngExt;
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, QueryOrder};

use super::zinc::licence::LadderEntry;
use crate::{
    models::{combo, combo_vehicle, track as zinc_track, vehicle as zinc_vehicle},
    safety::SafetyMode,
};

/// One allowed ZINC vehicle variant on the active combo, attached via
/// [`Combo::with_extension`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ZincComboEntry {
    pub(crate) zinc_vehicle_id: String,
    pub(crate) entry: LadderEntry,
}

impl ZincComboEntry {
    pub(crate) fn class(&self) -> Option<&str> {
        self.entry.class.as_deref()
    }
}

/// ZINC-specific metadata attached to every director [`Combo`] produced by
/// [`DbRotation`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ZincComboMeta {
    pub(crate) combo_id: String,
    pub(crate) author: Option<String>,
    pub(crate) safety_mode: SafetyMode,
    pub(crate) min_safety_rating: Option<i16>,
    pub(crate) entries: Vec<ZincComboEntry>,
}

impl ZincComboMeta {
    /// Resolve which [`ZincComboEntry`] a driver is running on this combo.
    ///
    /// With an observed setup, `handicap` must satisfy the variant even when
    /// it is the only variant of this vehicle. Match the exact variant or the
    /// least-restricted variant the driver's handicap satisfies.
    pub(crate) fn resolve_entry(
        &self,
        vehicle: Vehicle,
        handicap: Option<Handicap>,
    ) -> Option<&ZincComboEntry> {
        let mut matches = self.entries.iter().filter(|e| e.entry.vehicle == vehicle);
        let first = matches.next()?;
        if matches.next().is_none() && handicap.is_none() {
            return Some(first);
        }
        let actual = handicap?;
        let all = || self.entries.iter().filter(|e| e.entry.vehicle == vehicle);
        if let Some(exact) = all().find(|e| e.entry.handicap == actual) {
            return Some(exact);
        }
        // Pick the least-restricted entry that the driver's actual handicap
        // satisfies (highest power / lowest ballast within what they ran).
        all()
            .filter(|e| e.entry.satisfied_by(actual))
            .min_by_key(|e| (e.entry.handicap.intake_restriction, e.entry.handicap.mass))
    }
}

#[derive(Debug, Default)]
struct ShuffleBag {
    seen: HashSet<String>,
    last_id: Option<String>,
}

impl ShuffleBag {
    fn non_repeating_candidates<'a>(
        &self,
        eligible: &[usize],
        id_of: impl Fn(usize) -> &'a str,
    ) -> Vec<usize> {
        eligible
            .iter()
            .copied()
            .filter(|&idx| eligible.len() == 1 || self.last_id.as_deref() != Some(id_of(idx)))
            .collect()
    }

    fn pick<T>(
        &mut self,
        items: &[T],
        id_of: impl Fn(&T) -> &str,
        weight_of: impl Fn(&T) -> f64,
        rng: &mut impl RngExt,
    ) -> Option<usize> {
        let eligible: Vec<usize> = items
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                let w = weight_of(item);
                w.is_finite() && w > 0.0
            })
            .map(|(index, _)| index)
            .collect();
        if eligible.is_empty() {
            return None;
        }
        let first_weight = weight_of(&items[eligible[0]]);
        let uniform = eligible
            .iter()
            .all(|&idx| (weight_of(&items[idx]) - first_weight).abs() <= f64::EPSILON);

        let chosen = if uniform {
            let mut candidates: Vec<usize> = eligible
                .iter()
                .copied()
                .filter(|&idx| !self.seen.contains(id_of(&items[idx])))
                .collect();
            if candidates.is_empty() {
                self.seen.clear();
                candidates = self.non_repeating_candidates(&eligible, |idx| id_of(&items[idx]));
            }
            let picked = candidates[rng.random_range(0..candidates.len())];
            let _ = self.seen.insert(id_of(&items[picked]).to_owned());
            picked
        } else {
            self.seen.clear();
            let candidates = self.non_repeating_candidates(&eligible, |idx| id_of(&items[idx]));
            let total: f64 = candidates.iter().map(|&idx| weight_of(&items[idx])).sum();
            let mut draw = rng.random_range(0.0..total);
            let mut picked = *candidates.last()?;
            for &idx in &candidates {
                draw -= weight_of(&items[idx]);
                if draw < 0.0 {
                    picked = idx;
                    break;
                }
            }
            picked
        };

        self.last_id = Some(id_of(&items[chosen]).to_owned());
        Some(chosen)
    }
}

fn filter_by_min_players<T>(
    items: Vec<T>,
    min_players_of: impl Fn(&T) -> Option<i16>,
    player_count: usize,
) -> Vec<T> {
    let meets_min = |item: &T| {
        min_players_of(item)
            .and_then(|min| usize::try_from(min).ok())
            .is_none_or(|min| player_count >= min)
    };
    if items.iter().any(&meets_min) {
        return items.into_iter().filter(meets_min).collect();
    }
    let min_required = items.iter().filter_map(&min_players_of).min();
    items
        .into_iter()
        .filter(|item| min_players_of(item) == min_required)
        .collect()
}

fn lock_unpoisoned<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[derive(Debug, Clone)]
struct LoadedCombo {
    combo: combo::Model,
    track: zinc_track::Model,
    fallback_track_name: Option<String>,
    entries: Vec<ZincComboEntry>,
}

impl LoadedCombo {
    fn to_director_combo(&self, practice_duration: Duration) -> anyhow::Result<Combo> {
        // Drivers choose their restrictions in the garage. Keep the director's
        // handicaps clear (including stale HCP from earlier combos), and enforce
        // each actual setup through ZINC's join requests.
        let mut seen = HashSet::new();
        let combo_vehicles: Vec<ComboVehicle> = self
            .entries
            .iter()
            .filter(|entry| seen.insert(entry.entry.vehicle))
            .map(|entry| ComboVehicle::new(entry.entry.vehicle))
            .collect();

        let meta = ZincComboMeta {
            combo_id: self.combo.id.clone(),
            author: self.track.author.clone(),
            safety_mode: self.combo.effective_safety_mode(&self.track),
            min_safety_rating: self.combo.min_safety_rating,
            entries: self.entries.clone(),
        };
        Ok(self
            .combo
            .to_director_combo(
                &self.track,
                self.fallback_track_name.as_deref(),
                combo_vehicles,
            )?
            .warmup(practice_duration)
            .with_extension(meta))
    }
}

/// Picks combos from `zinc_combo` with bag-shuffled randomness.
#[derive(Debug, Clone)]
pub(crate) struct DbRotation {
    database: DatabaseConnection,
    practice_duration: Duration,
    bag: Arc<Mutex<ShuffleBag>>,
}

impl DbRotation {
    pub(crate) fn new(database: DatabaseConnection, practice_duration: Duration) -> Self {
        Self {
            database,
            practice_duration,
            bag: Arc::new(Mutex::new(ShuffleBag::default())),
        }
    }

    /// Load a specific combo by id/slug for an admin `!rotate <id>` and record
    /// it in the shuffle bag so the next automatic pick won't repeat it.
    pub(crate) async fn load_combo(&self, id: &str) -> anyhow::Result<(String, Combo)> {
        let slug = id.trim().to_ascii_lowercase();
        ensure!(!slug.is_empty(), "specify a combo id, e.g. !rotate bl1");
        let loaded = load_by_id(&self.database, &slug)
            .await
            .context("failed to load zinc combo from database")?
            .ok_or_else(|| anyhow!("unknown combo '{slug}'"))?;
        let combo_id = loaded.combo.id.clone();
        let combo = loaded.to_director_combo(self.practice_duration)?;
        let mut guard = lock_unpoisoned(&self.bag);
        let _ = guard.seen.insert(combo_id.clone());
        guard.last_id = Some(combo_id.clone());
        Ok((combo_id, combo))
    }

    /// Verify at startup that at least one rotatable combo exists and converts
    /// cleanly, so a misseeded database fails before connecting to LFS.
    pub(crate) async fn ensure_ready(&self) -> anyhow::Result<()> {
        let combos = load_rotatable(&self.database).await?;
        ensure!(
            !combos.is_empty(),
            "zinc_combo has no combos with weight > 0; seed assets/zinc/combos/*.yaml first"
        );
        for loaded in combos {
            let _ = loaded.to_director_combo(self.practice_duration)?;
        }
        Ok(())
    }
}

impl Rotation for DbRotation {
    fn next(
        &mut self,
        _current: Option<&Combo>,
        world: &World,
    ) -> BoxFuture<'static, Result<Combo, RotationError>> {
        let database = self.database.clone();
        let practice_duration = self.practice_duration;
        let bag = Arc::clone(&self.bag);
        let player_count = world.connection_count();
        async move {
            let loaded = load_rotatable(&database)
                .await
                .context("failed to load zinc combos from database")?;
            let mut combos =
                filter_by_min_players(loaded, |loaded| loaded.combo.min_players, player_count);
            let chosen_idx = {
                let mut guard = lock_unpoisoned(&bag);
                let mut rng = rand::rng();
                guard
                    .pick(
                        &combos,
                        |loaded| loaded.combo.id.as_str(),
                        |loaded| loaded.combo.weight,
                        &mut rng,
                    )
                    .ok_or_else(|| anyhow!("no rotatable zinc combos in database"))?
            };
            let combo = combos
                .swap_remove(chosen_idx)
                .to_director_combo(practice_duration)?;
            Ok::<_, RotationError>(combo)
        }
        .boxed()
    }
}

async fn load_rotatable(database: &DatabaseConnection) -> anyhow::Result<Vec<LoadedCombo>> {
    let combos = combo::Entity::find()
        .filter(combo::Column::Enabled.eq(true))
        .filter(combo::Column::Weight.gt(0.0))
        .order_by_asc(combo::Column::Id)
        .all(database)
        .await?;
    hydrate_combos(database, combos).await
}

async fn load_by_id(
    database: &DatabaseConnection,
    id: &str,
) -> anyhow::Result<Option<LoadedCombo>> {
    let Some(model) = combo::Entity::find_by_id(id.to_owned())
        .one(database)
        .await?
    else {
        return Ok(None);
    };
    let mut loaded = hydrate_combos(database, vec![model]).await?;
    Ok(loaded.pop())
}

async fn hydrate_combos(
    database: &DatabaseConnection,
    combos: Vec<combo::Model>,
) -> anyhow::Result<Vec<LoadedCombo>> {
    if combos.is_empty() {
        return Ok(Vec::new());
    }

    let zinc_track_ids: Vec<String> = combos.iter().map(|c| c.zinc_track_id.clone()).collect();
    let zinc_tracks: HashMap<String, zinc_track::Model> = zinc_track::Entity::find()
        .filter(zinc_track::Column::Id.is_in(zinc_track_ids))
        .all(database)
        .await?
        .into_iter()
        .map(|track| (track.id.clone(), track))
        .collect();

    let core_track_ids: Vec<TrackId> = zinc_tracks.values().map(|t| t.track_id).collect();
    let core_track_names: HashMap<TrackId, String> = core_models::track::Entity::find()
        .filter(core_models::track::Column::Id.is_in(core_track_ids))
        .all(database)
        .await?
        .into_iter()
        .map(|track| (track.id, track.name))
        .collect();

    let combo_ids: Vec<String> = combos.iter().map(|c| c.id.clone()).collect();
    let combo_vehicle_rows = combo_vehicle::Entity::find()
        .filter(combo_vehicle::Column::ComboId.is_in(combo_ids))
        .order_by_asc(combo_vehicle::Column::ZincVehicleId)
        .all(database)
        .await?;

    let zinc_vehicle_ids: Vec<String> = combo_vehicle_rows
        .iter()
        .map(|row| row.zinc_vehicle_id.clone())
        .collect();
    let zinc_vehicles: HashMap<String, zinc_vehicle::Model> = if zinc_vehicle_ids.is_empty() {
        HashMap::new()
    } else {
        zinc_vehicle::Entity::find()
            .filter(zinc_vehicle::Column::Id.is_in(zinc_vehicle_ids))
            .all(database)
            .await?
            .into_iter()
            .map(|row| (row.id.clone(), row))
            .collect()
    };

    let names = zinc_vehicle::catalogue_names(
        database,
        zinc_vehicles.values().map(|vehicle| vehicle.vehicle_id),
    )
    .await?;

    let mut entries_by_combo: HashMap<String, Vec<ZincComboEntry>> = HashMap::new();
    for row in combo_vehicle_rows {
        if let Some(zv) = zinc_vehicles.get(&row.zinc_vehicle_id) {
            entries_by_combo
                .entry(row.combo_id)
                .or_default()
                .push(ZincComboEntry {
                    zinc_vehicle_id: zv.id.clone(),
                    entry: LadderEntry {
                        vehicle: zv.vehicle_id.0,
                        name: zv.display_name(names.get(&zv.vehicle_id).map(String::as_str)),
                        class: zv.class.clone(),
                        handicap: zv.handicap(),
                        tyres: zv.tyres.clone(),
                        min_safety_rating: zv.min_safety_rating,
                    },
                });
        }
    }

    combos
        .into_iter()
        .map(|combo_model| {
            let track = zinc_tracks
                .get(&combo_model.zinc_track_id)
                .cloned()
                .ok_or_else(|| {
                    anyhow!(
                        "combo {} references missing zinc_track {}",
                        combo_model.id,
                        combo_model.zinc_track_id
                    )
                })?;
            let fallback_track_name = core_track_names.get(&track.track_id).cloned();
            let entries = entries_by_combo.remove(&combo_model.id).unwrap_or_default();
            Ok(LoadedCombo {
                combo: combo_model,
                track,
                fallback_track_name,
                entries,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::{SeedableRng, rngs::SmallRng};

    fn combo_entry(
        id: &str,
        vehicle: Vehicle,
        handicap: Handicap,
        class: Option<&str>,
    ) -> ZincComboEntry {
        ZincComboEntry {
            zinc_vehicle_id: id.into(),
            entry: LadderEntry {
                vehicle,
                class: class.map(str::to_owned),
                handicap,
                ..LadderEntry::unrestricted(vehicle)
            },
        }
    }

    #[test]
    fn rotation_leaves_standard_and_mod_handicaps_to_driver_setups() {
        let mut loaded = LoadedCombo {
            combo: combo::Model {
                id: "test".into(),
                zinc_track_id: "bl1".into(),
                race_length_kind: "laps".into(),
                race_length: 3,
                wind: 0,
                start_order: "finish".into(),
                must_pit: false,
                races: 1,
                times: None,
                safety_mode: None,
                min_safety_rating: None,
                min_players: None,
                enabled: true,
                weight: 1.0,
            },
            track: zinc_track::Model {
                id: "bl1".into(),
                track_id: TrackId("BL1".parse().unwrap()),
                name: None,
                layout: None,
                author: None,
                times: serde_json::json!([]),
                safety_mode: SafetyMode::Standard,
            },
            fallback_track_name: None,
            entries: vec![
                combo_entry("fxo3", Vehicle::Fxo, Handicap::new(50, 25), None),
                combo_entry("mod", Vehicle::Mod(123), Handicap::new(50, 25), None),
            ],
        };
        for shared in [false, true] {
            if shared {
                loaded
                    .entries
                    .push(combo_entry("fxo", Vehicle::Fxo, Handicap::NONE, None));
            }
            let combo = loaded.to_director_combo(Duration::from_secs(30)).unwrap();
            assert_eq!(combo.vehicles.len(), 2);
            assert!(combo.vehicles.iter().all(|entry| entry.handicap.is_none()));
            assert_eq!(
                combo.extension::<ZincComboMeta>().unwrap().entries,
                loaded.entries
            );
        }
    }

    #[test]
    fn shuffle_bag_plays_each_once_per_pass_and_never_back_to_back() {
        let items: Vec<(String, f64, u32)> = vec![
            ("a".into(), 1.0, 1),
            ("b".into(), 1.0, 2),
            ("c".into(), 1.0, 3),
        ];
        for seed in 0..50u64 {
            let mut rng = SmallRng::seed_from_u64(seed);
            let mut bag = ShuffleBag::default();
            let drawn: Vec<String> = (0..items.len() * 10)
                .map(|_| {
                    let idx = bag
                        .pick(&items, |x| x.0.as_str(), |x| x.1, &mut rng)
                        .unwrap();
                    items[idx].0.clone()
                })
                .collect();
            for pass in drawn.chunks(items.len()) {
                let mut sorted = pass.to_vec();
                sorted.sort();
                assert_eq!(sorted, ["a", "b", "c"], "seed {seed}");
            }
            assert!(
                drawn.windows(2).all(|pair| pair[0] != pair[1]),
                "seed {seed}: {drawn:?}"
            );
        }
    }

    #[test]
    fn weighted_rotation_skips_zero_and_favours_higher_weights() {
        let items: Vec<(String, f64, u32)> = vec![
            ("zero".into(), 0.0, 0),
            ("rare".into(), 1.0, 1),
            ("common".into(), 5.0, 2),
            ("mid".into(), 2.0, 3),
        ];
        let mut rng = SmallRng::seed_from_u64(42);
        let mut bag = ShuffleBag::default();
        let mut counts: HashMap<String, usize> = HashMap::new();
        let mut prev: Option<String> = None;
        for _ in 0..2000 {
            let idx = bag
                .pick(&items, |x| x.0.as_str(), |x| x.1, &mut rng)
                .unwrap();
            let picked = items[idx].0.clone();
            assert_ne!(picked, "zero");
            if let Some(last) = &prev {
                assert_ne!(last, &picked);
            }
            *counts.entry(picked.clone()).or_default() += 1;
            prev = Some(picked);
        }
        assert!(counts["common"] > counts["mid"]);
        assert!(counts["mid"] > counts["rare"]);
    }

    #[test]
    fn resolve_entry_matches_single_and_multi_variant_vehicles() {
        let meta = ZincComboMeta {
            min_safety_rating: None,
            combo_id: "aston-cadet".into(),
            author: None,
            safety_mode: SafetyMode::Standard,
            entries: vec![
                combo_entry("xfg", Vehicle::Xfg, Handicap::default(), Some("Class C")),
                combo_entry("fxo3", Vehicle::Fxo, Handicap::new(0, 25), Some("Class B")),
                combo_entry("fxo", Vehicle::Fxo, Handicap::default(), Some("Class A")),
            ],
        };

        // Single variant on the combo resolves even without observed handicap.
        assert_eq!(
            meta.resolve_entry(Vehicle::Xfg, None)
                .map(|e| e.zinc_vehicle_id.as_str()),
            Some("xfg")
        );
        // Multi-variant resolves by exact handicap.
        assert_eq!(
            meta.resolve_entry(Vehicle::Fxo, Some(Handicap::new(0, 25)))
                .map(|e| (e.zinc_vehicle_id.as_str(), e.class())),
            Some(("fxo3", Some("Class B")))
        );
        assert_eq!(
            meta.resolve_entry(Vehicle::Fxo, Some(Handicap::default()))
                .map(|e| (e.zinc_vehicle_id.as_str(), e.class())),
            Some(("fxo", Some("Class A")))
        );
        // Unknown handicap on a multi-variant vehicle refuses to guess.
        assert!(meta.resolve_entry(Vehicle::Fxo, None).is_none());
    }

    #[test]
    fn filter_by_min_players_respects_threshold_and_falls_back_to_lowest() {
        fn pick_ids<'a>(items: &[(&'a str, Option<i16>)], players: usize) -> Vec<&'a str> {
            filter_by_min_players(items.to_vec(), |x| x.1, players)
                .into_iter()
                .map(|x| x.0)
                .collect()
        }

        let combos = vec![("open", None), ("small", Some(2)), ("grid", Some(6))];
        assert_eq!(pick_ids(&combos, 0), ["open"]);
        assert_eq!(pick_ids(&combos, 1), ["open"]);
        assert_eq!(pick_ids(&combos, 2), ["open", "small"]);
        assert_eq!(pick_ids(&combos, 5), ["open", "small"]);
        assert_eq!(pick_ids(&combos, 6), ["open", "small", "grid"]);

        // When every combo has a minimum higher than the current count (e.g.
        // startup with 0 drivers), fall back to the lowest-requirement tier.
        let all_gated = vec![
            ("small-a", Some(2)),
            ("small-b", Some(2)),
            ("grid", Some(6)),
        ];
        assert_eq!(pick_ids(&all_gated, 0), ["small-a", "small-b"]);
        assert_eq!(pick_ids(&all_gated, 6), ["small-a", "small-b", "grid"]);
    }
}

#[cfg(test)]
mod database_tests {
    use super::*;
    use crate::services::catalogue;
    use sea_orm::{SqlxPostgresConnector, TransactionTrait};

    #[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
    #[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
    async fn rotation_carries_seeded_safety_requirements(pool: sqlx::PgPool) -> anyhow::Result<()> {
        let database = SqlxPostgresConnector::from_sqlx_postgres_pool(pool);
        lfsplanet_core::catalogue::fixtures::tracks(&database).await?;
        lfsplanet_core::catalogue::fixtures::vehicles(&database).await?;
        let vehicles = catalogue::SourceVehicles {
            source: "vehicles.yaml".into(),
            definition: serde_saphyr::from_str(
                "classes:\n  - name: Starter\n    vehicles:\n      - vehicle: UF1\n        min_safety_rating: 3.0\n        tyres: [RoadNormal, RoadSuper]\n",
            )?,
        };
        let track = catalogue::SourceTrack {
            source: "so1.yaml".into(),
            definition: serde_saphyr::from_str("track: SO1\n")?,
        };
        let combo = catalogue::SourceCombo {
            source: "so1.yaml".into(),
            definition: serde_saphyr::from_str(
                "track: so1\nlength: { laps: 3 }\nvehicles: [uf1]\nmin_safety_rating: 2.75\n",
            )?,
        };
        let tx = database.begin().await?;
        catalogue::apply(&tx, &[vehicles], &[track], &[combo]).await?;
        tx.commit().await?;
        let mut rotation = DbRotation::new(database, Duration::from_secs(30));
        let rotated = rotation
            .next(None, &World::new())
            .await
            .expect("seeded combo rotates");
        let meta = rotated
            .extension::<ZincComboMeta>()
            .expect("combo metadata");
        assert_eq!(meta.min_safety_rating, Some(275));
        assert_eq!(meta.entries[0].entry.min_safety_rating, Some(300));
        assert_eq!(
            meta.entries[0].entry.tyres.names(),
            ["RoadNormal", "RoadSuper"]
        );
        assert_eq!(meta.entries[0].entry.name.as_deref(), Some("UF 1000"));
        let ladder = super::super::zinc::licence::Ladder::load(&rotation.database).await?;
        assert_eq!(
            ladder
                .entries_for(Vehicle::Uf1)
                .next()
                .unwrap()
                .1
                .name
                .as_deref(),
            Some("UF 1000")
        );
        Ok(())
    }
}
