//! Database-backed combo rotation with in-memory bag shuffling.
//!
//! Each `next` queries enabled `zinc_combo` rows (joined with `zinc_track`,
//! `track`, and `zinc_vehicle`) from PostgreSQL so newly seeded, edited, or
//! disabled combos take effect on the next rotation without restarting ZINC.
//! An in-memory bag tracks which combos have already played in the current pass
//! so every combo runs once before any repeats, and a new pass never opens with
//! the combo that just finished.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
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

use crate::{
    models::{combo, combo_vehicle, track as zinc_track, vehicle as zinc_vehicle},
    safety::SafetyMode,
};

/// One allowed ZINC vehicle variant on the active combo, attached via
/// [`Combo::with_extension`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ZincComboEntry {
    pub(crate) zinc_vehicle_id: String,
    pub(crate) vehicle: Vehicle,
    pub(crate) handicap: Handicap,
    pub(crate) tyres: crate::tyres::TyreChoices,
    pub(crate) class: Option<String>,
    pub(crate) min_safety_rating: Option<i16>,
}

/// ZINC-specific metadata attached to every director [`Combo`] produced by
/// [`DbRotation`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ZincComboMeta {
    pub(crate) combo_id: String,
    pub(crate) safety_mode: SafetyMode,
    pub(crate) min_safety_rating: Option<i16>,
    pub(crate) entries: Vec<ZincComboEntry>,
}

impl ZincComboMeta {
    /// A sole variant is enforced by RaceDirector on spawn; otherwise use the
    /// handicap reported in the driver's setup.
    pub(crate) fn effective_handicap(&self, vehicle: Vehicle, actual: Handicap) -> Handicap {
        self.single_entry(vehicle)
            .map_or(actual, |entry| entry.handicap)
    }

    /// Returns the sole [`ZincComboEntry`] for `vehicle` if this combo allows
    /// exactly one variant of it.
    pub(crate) fn single_entry(&self, vehicle: Vehicle) -> Option<&ZincComboEntry> {
        let mut matches = self.entries.iter().filter(|e| e.vehicle == vehicle);
        let first = matches.next()?;
        matches.next().is_none().then_some(first)
    }

    /// Resolve which [`ZincComboEntry`] a driver is running on this combo.
    ///
    /// When a base `vehicle` appears once on the combo, it matches
    /// unconditionally. When multiple restricted/unrestricted variants share a
    /// base vehicle, `handicap` is used to match the exact variant or the
    /// least-restricted variant the driver's handicap satisfies.
    pub(crate) fn resolve_entry(
        &self,
        vehicle: Vehicle,
        handicap: Option<Handicap>,
    ) -> Option<&ZincComboEntry> {
        let mut matches = self.entries.iter().filter(|e| e.vehicle == vehicle);
        let first = matches.next()?;
        let rest: Vec<&ZincComboEntry> = matches.collect();
        if rest.is_empty() {
            return Some(first);
        }
        let actual = handicap?;
        let all = std::iter::once(first).chain(rest);
        if let Some(exact) = all.clone().find(|e| e.handicap == actual) {
            return Some(exact);
        }
        // Pick the least-restricted entry that the driver's actual handicap
        // satisfies (highest power / lowest ballast within what they ran).
        all.filter(|e| {
            actual.mass >= e.handicap.mass
                && actual.intake_restriction >= e.handicap.intake_restriction
        })
        .min_by_key(|e| (e.handicap.intake_restriction, e.handicap.mass))
    }
}

#[derive(Debug, Default)]
struct ShuffleBag {
    seen: HashSet<String>,
    last_id: Option<String>,
}

impl ShuffleBag {
    fn pick<'a, T>(
        &mut self,
        items: &'a [(String, T)],
        rng: &mut impl RngExt,
    ) -> Option<&'a (String, T)> {
        if items.is_empty() {
            return None;
        }
        let mut candidates: Vec<usize> = items
            .iter()
            .enumerate()
            .filter(|(_, (id, _))| !self.seen.contains(id))
            .map(|(index, _)| index)
            .collect();
        if candidates.is_empty() {
            self.seen.clear();
            candidates = items
                .iter()
                .enumerate()
                .filter(|(_, (id, _))| {
                    items.len() == 1 || self.last_id.as_deref() != Some(id.as_str())
                })
                .map(|(index, _)| index)
                .collect();
        }
        let chosen = candidates[rng.random_range(0..candidates.len())];
        let (id, _) = &items[chosen];
        let _ = self.seen.insert(id.clone());
        self.last_id = Some(id.clone());
        Some(&items[chosen])
    }
}

#[derive(Debug, Clone)]
struct LoadedCombo {
    combo: combo::Model,
    track: zinc_track::Model,
    fallback_track_name: Option<String>,
    entries: Vec<ZincComboEntry>,
}

impl LoadedCombo {
    fn to_director_combo(&self) -> anyhow::Result<Combo> {
        // When a base vehicle has a single variant on this combo, pass its
        // Handicap to RaceDirector so Hcp/Plh applies it automatically. When
        // multiple variants coexist (e.g. fxo3 + FXO), leave the base car
        // unrestricted in Hcp and enforce per-driver in join_request.
        let mut order: Vec<Vehicle> = Vec::new();
        let mut handicaps: HashMap<Vehicle, Option<Handicap>> = HashMap::new();
        for entry in &self.entries {
            handicaps
                .entry(entry.vehicle)
                .and_modify(|h| *h = None)
                .or_insert_with(|| {
                    order.push(entry.vehicle);
                    Some(entry.handicap)
                });
        }
        let combo_vehicles: Vec<ComboVehicle> = order
            .into_iter()
            .map(|vehicle| match handicaps[&vehicle] {
                Some(h) => ComboVehicle::new(vehicle).handicap(h),
                None => ComboVehicle::new(vehicle),
            })
            .collect();

        let meta = ZincComboMeta {
            combo_id: self.combo.id.clone(),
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
            .with_extension(meta))
    }
}

/// Picks combos from `zinc_combo` with bag-shuffled randomness.
#[derive(Debug, Clone)]
pub(crate) struct DbRotation {
    database: DatabaseConnection,
    bag: Arc<Mutex<ShuffleBag>>,
}

impl DbRotation {
    pub(crate) fn new(database: DatabaseConnection) -> Self {
        Self {
            database,
            bag: Arc::new(Mutex::new(ShuffleBag::default())),
        }
    }

    /// Verify at startup that at least one enabled combo exists and converts
    /// cleanly, so a misseeded database fails before connecting to LFS.
    pub(crate) async fn ensure_ready(&self) -> anyhow::Result<()> {
        let combos = load_enabled(&self.database).await?;
        ensure!(
            !combos.is_empty(),
            "zinc_combo has no enabled combos; seed assets/zinc/combos/*.yaml first"
        );
        for loaded in combos {
            let _ = loaded.to_director_combo()?;
        }
        Ok(())
    }
}

impl Rotation for DbRotation {
    fn next(
        &mut self,
        _current: Option<&Combo>,
        _world: &World,
    ) -> BoxFuture<'static, Result<Combo, RotationError>> {
        let database = self.database.clone();
        let bag = Arc::clone(&self.bag);
        async move {
            let combos = load_enabled(&database)
                .await
                .context("failed to load zinc combos from database")?;
            let keyed: Vec<(String, LoadedCombo)> = combos
                .into_iter()
                .map(|loaded| (loaded.combo.id.clone(), loaded))
                .collect();
            let chosen = {
                let mut guard = bag
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                let mut rng = rand::rng();
                guard
                    .pick(&keyed, &mut rng)
                    .map(|(_, loaded)| loaded.clone())
                    .ok_or_else(|| anyhow!("no enabled zinc combos in database"))?
            };
            let combo = chosen.to_director_combo()?;
            Ok::<_, RotationError>(combo)
        }
        .boxed()
    }
}

async fn load_enabled(database: &DatabaseConnection) -> anyhow::Result<Vec<LoadedCombo>> {
    let combos = combo::Entity::find()
        .filter(combo::Column::Enabled.eq(true))
        .order_by_asc(combo::Column::Id)
        .all(database)
        .await?;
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

    let mut entries_by_combo: HashMap<String, Vec<ZincComboEntry>> = HashMap::new();
    for row in combo_vehicle_rows {
        if let Some(zv) = zinc_vehicles.get(&row.zinc_vehicle_id) {
            entries_by_combo
                .entry(row.combo_id)
                .or_default()
                .push(ZincComboEntry {
                    zinc_vehicle_id: zv.id.clone(),
                    vehicle: zv.vehicle_id.0,
                    handicap: zv.handicap(),
                    tyres: zv.tyres.clone(),
                    class: zv.class.clone(),
                    min_safety_rating: zv.min_safety_rating,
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

    #[test]
    fn shuffle_bag_plays_each_once_per_pass_and_never_back_to_back() {
        let items: Vec<(String, u32)> = vec![("a".into(), 1), ("b".into(), 2), ("c".into(), 3)];
        for seed in 0..50u64 {
            let mut rng = SmallRng::seed_from_u64(seed);
            let mut bag = ShuffleBag::default();
            let drawn: Vec<String> = (0..items.len() * 10)
                .map(|_| bag.pick(&items, &mut rng).unwrap().0.clone())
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
    fn resolve_entry_matches_single_and_multi_variant_vehicles() {
        let meta = ZincComboMeta {
            min_safety_rating: None,
            combo_id: "aston-cadet".into(),
            safety_mode: SafetyMode::Standard,
            entries: vec![
                ZincComboEntry {
                    min_safety_rating: None,
                    zinc_vehicle_id: "xfg".into(),
                    vehicle: Vehicle::Xfg,
                    handicap: Handicap::default(),
                    tyres: crate::tyres::TyreChoices::default(),
                    class: Some("Class C".into()),
                },
                ZincComboEntry {
                    min_safety_rating: None,
                    zinc_vehicle_id: "fxo3".into(),
                    vehicle: Vehicle::Fxo,
                    handicap: Handicap::new(0, 25),
                    tyres: crate::tyres::TyreChoices::default(),
                    class: Some("Class B".into()),
                },
                ZincComboEntry {
                    min_safety_rating: None,
                    zinc_vehicle_id: "fxo".into(),
                    vehicle: Vehicle::Fxo,
                    handicap: Handicap::default(),
                    tyres: crate::tyres::TyreChoices::default(),
                    class: Some("Class A".into()),
                },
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
                .map(|e| (e.zinc_vehicle_id.as_str(), e.class.as_deref())),
            Some(("fxo3", Some("Class B")))
        );
        assert_eq!(
            meta.resolve_entry(Vehicle::Fxo, Some(Handicap::default()))
                .map(|e| (e.zinc_vehicle_id.as_str(), e.class.as_deref())),
            Some(("fxo", Some("Class A")))
        );
        // Unknown handicap on a multi-variant vehicle refuses to guess.
        assert!(meta.resolve_entry(Vehicle::Fxo, None).is_none());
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
        let mut rotation = DbRotation::new(database);
        let rotated = rotation
            .next(None, &World::new())
            .await
            .expect("seeded combo rotates");
        let meta = rotated
            .extension::<ZincComboMeta>()
            .expect("combo metadata");
        assert_eq!(meta.min_safety_rating, Some(275));
        assert_eq!(meta.entries[0].min_safety_rating, Some(300));
        assert_eq!(meta.entries[0].tyres.names(), ["RoadNormal", "RoadSuper"]);
        Ok(())
    }
}
