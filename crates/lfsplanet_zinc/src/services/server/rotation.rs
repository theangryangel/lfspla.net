//! Database-backed combo rotation driven by recent `zinc_round` history.
//!
//! Each `next` queries rotatable `zinc_combo` rows (`weight > 0`, joined with
//! `zinc_track`, `track`, and `zinc_vehicle`) alongside each combo's latest
//! `ended_at` from `zinc_round`. Newly seeded, edited, or disabled combos take
//! effect on the next rotation without restarting ZINC, and recency survives
//! restarts.
//!
//! From the eligible pool (excluding the active combo and, when possible, the
//! same LFS track site), the least-recently-played half (with never-played
//! combos first) is drawn by `weight`, scaled down by a soft class-recency
//! decay across the last four distinct combos so back-to-back same-class
//! streaks stay rare without outright banning repeats.

use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};

use anyhow::{Context, anyhow, ensure};
use insim::core::{track::Track, vehicle::Vehicle};
use insim_extra::director::{AllowedVehicle, DirectorConfig, Handicap};
use lfsplanet_core::{models as core_models, track_id::TrackId};
use sea_orm::{
    ColumnTrait, DatabaseConnection, DbBackend, EntityTrait, FromQueryResult, QueryFilter,
    QueryOrder, Statement,
};

use super::zinc::licence::VehicleEntry;
use crate::{
    models::{combo, combo_vehicle, track as zinc_track, vehicle as zinc_vehicle},
    safety::SafetyMode,
};

/// Shortened post-finish grace window once every live entrant has finished.
pub(crate) const AUTO_END_SETTLE: Duration = Duration::from_secs(10);

/// One allowed ZINC vehicle variant on the active combo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ZincComboEntry {
    pub(crate) zinc_vehicle_id: String,
    pub(crate) entry: VehicleEntry,
}

impl ZincComboEntry {
    pub(crate) fn class(&self) -> Option<&str> {
        self.entry.class.as_deref()
    }
}

/// ZINC-specific metadata paired with every [`DirectorConfig`] produced by
/// [`DbRotation`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ZincComboMeta {
    pub(crate) combo_id: String,
    pub(crate) display_name: String,
    pub(crate) author: Option<String>,
    pub(crate) safety_mode: SafetyMode,
    pub(crate) entries: Vec<ZincComboEntry>,
}

/// A loaded ZINC combo: the [`DirectorConfig`] sent to `insim_extra::director`
/// alongside ZINC's own metadata.
#[derive(Debug, Clone)]
pub(crate) struct ZincCombo {
    pub(crate) config: DirectorConfig,
    pub(crate) meta: ZincComboMeta,
}

impl ZincCombo {
    pub(crate) fn display_name(&self) -> &str {
        &self.meta.display_name
    }
}

impl ZincComboMeta {
    /// Resolve which [`ZincComboEntry`] a driver is running on this combo.
    ///
    /// With an observed setup, `handicap` must satisfy the variant even when
    /// it is the only variant of this vehicle. Match the exact variant or the
    /// most-restricted variant the driver's handicap satisfies.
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
        // Pick the most-restricted entry that the driver's actual handicap
        // satisfies (tightest fit to what they actually ran).
        all()
            .filter(|e| e.entry.satisfied_by(actual))
            .max_by_key(|e| (e.entry.handicap.intake_restriction, e.entry.handicap.mass))
    }
}

pub(crate) fn track_site(track: Track) -> &'static str {
    let code = track.code();
    code.get(..2).unwrap_or(code)
}

#[derive(Debug, Clone)]
struct LoadedCombo {
    combo: combo::Model,
    track: zinc_track::Model,
    fallback_track_name: Option<String>,
    entries: Vec<ZincComboEntry>,
}

impl LoadedCombo {
    fn to_zinc_combo(
        &self,
        practice_duration: Duration,
        restart_after: Duration,
    ) -> anyhow::Result<ZincCombo> {
        // Drivers choose their restrictions in the garage. Keep the director's
        // handicaps clear (including stale HCP from earlier combos), and enforce
        // each actual setup through ZINC's join requests.
        let mut seen = HashSet::new();
        let combo_vehicles: Vec<AllowedVehicle> = self
            .entries
            .iter()
            .filter(|entry| seen.insert(entry.entry.vehicle))
            .map(|entry| AllowedVehicle::new(entry.entry.vehicle))
            .collect();

        let config = self
            .combo
            .to_director_config(&self.track, combo_vehicles)?
            .practice(practice_duration)
            .auto_end(restart_after, Some(AUTO_END_SETTLE));
        let display_name = self
            .track
            .name
            .clone()
            .or_else(|| self.fallback_track_name.clone())
            .unwrap_or_else(|| config.track.to_string());
        let meta = ZincComboMeta {
            combo_id: self.combo.id.clone(),
            display_name,
            author: self.track.author.clone(),
            safety_mode: self.combo.effective_safety_mode(&self.track),
            entries: self.entries.clone(),
        };
        Ok(ZincCombo { config, meta })
    }
}

/// Picks combos from `zinc_combo` using `zinc_round` recency and combo weights.
#[derive(Debug, Clone)]
pub(crate) struct DbRotation {
    database: DatabaseConnection,
    practice_duration: Duration,
    restart_after: Duration,
}

impl DbRotation {
    pub(crate) fn new(
        database: DatabaseConnection,
        practice_duration: Duration,
        restart_after: Duration,
    ) -> Self {
        Self {
            database,
            practice_duration,
            restart_after,
        }
    }

    /// Pick and load the next combo in rotation.
    pub(crate) async fn next_combo(
        &self,
        current_combo_id: Option<String>,
        current_site: Option<String>,
        player_count: i32,
    ) -> anyhow::Result<ZincCombo> {
        let chosen_id =
            pick_next_combo_id(&self.database, current_combo_id, current_site, player_count)
                .await
                .context("failed to pick next zinc combo from database")?
                .ok_or_else(|| anyhow!("no rotatable zinc combos in database"))?;
        let loaded = load_by_id(&self.database, &chosen_id)
            .await
            .context("failed to load selected zinc combo from database")?
            .ok_or_else(|| anyhow!("selected combo '{chosen_id}' no longer exists"))?;
        loaded.to_zinc_combo(self.practice_duration, self.restart_after)
    }

    /// Load a specific combo by id/slug for an admin `!rotate <id>`.
    pub(crate) async fn load_combo(&self, id: &str) -> anyhow::Result<ZincCombo> {
        let slug = id.trim().to_ascii_lowercase();
        ensure!(!slug.is_empty(), "specify a combo id, e.g. !rotate bl1");
        let loaded = load_by_id(&self.database, &slug)
            .await
            .context("failed to load zinc combo from database")?
            .ok_or_else(|| anyhow!("unknown combo '{slug}'"))?;
        loaded.to_zinc_combo(self.practice_duration, self.restart_after)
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
            let _ = loaded.to_zinc_combo(self.practice_duration, self.restart_after)?;
        }
        Ok(())
    }
}

#[derive(Debug, FromQueryResult)]
struct PickedCombo {
    id: String,
}

const PICK_NEXT_COMBO_SQL: &str = "WITH candidates AS ( \
     SELECT c.id, LEFT(t.track_id, 2) AS site, c.weight, c.min_players, \
            MAX(r.ended_at) AS last_played \
     FROM zinc_combo c \
     JOIN zinc_track t ON t.id = c.zinc_track_id \
     LEFT JOIN zinc_round r ON r.combo_id = c.id \
     WHERE c.enabled = TRUE AND c.weight > 0 \
     GROUP BY c.id, t.track_id, c.weight, c.min_players \
 ), \
 recent AS ( \
     SELECT id, site FROM candidates \
     WHERE last_played IS NOT NULL \
     ORDER BY last_played DESC LIMIT 1 \
 ), \
 recent_combos AS ( \
     SELECT combo_id, \
            ROW_NUMBER() OVER (ORDER BY sort_rank ASC, last_ended DESC NULLS LAST) AS lag \
     FROM ( \
         SELECT combo_id, \
                MIN(sort_rank) AS sort_rank, \
                MAX(ended_at) AS last_ended \
         FROM ( \
             SELECT $1::text AS combo_id, 0 AS sort_rank, NULL::timestamptz AS ended_at \
             WHERE $1::text IS NOT NULL \
             UNION ALL \
             SELECT r.combo_id, 1 AS sort_rank, r.ended_at \
             FROM zinc_round r \
             WHERE r.combo_id IS NOT NULL \
         ) raw_history \
         GROUP BY combo_id \
     ) deduped \
     ORDER BY sort_rank ASC, last_ended DESC NULLS LAST \
     LIMIT 4 \
 ), \
 combo_classes AS ( \
     SELECT DISTINCT cv.combo_id, v.class \
     FROM zinc_combo_vehicle cv \
     JOIN zinc_vehicle v ON v.id = cv.zinc_vehicle_id \
     WHERE v.class IS NOT NULL \
 ), \
 class_penalties AS ( \
     SELECT c.id, \
            COALESCE( \
                EXP(SUM(LN( \
                    CASE rc.lag \
                        WHEN 1 THEN 0.15::double precision \
                        WHEN 2 THEN 0.35::double precision \
                        WHEN 3 THEN 0.60::double precision \
                        WHEN 4 THEN 0.80::double precision \
                        ELSE 1.0::double precision \
                    END \
                ))), \
                1.0::double precision \
            ) AS class_decay \
     FROM candidates c \
     LEFT JOIN recent_combos rc ON EXISTS ( \
         SELECT 1 \
         FROM combo_classes cc1 \
         JOIN combo_classes cc2 ON cc2.class = cc1.class \
         WHERE cc1.combo_id = c.id AND cc2.combo_id = rc.combo_id \
     ) \
     GROUP BY c.id \
 ), \
 eligible AS ( \
     SELECT c.id, c.weight, cp.class_decay, c.last_played, \
            CASE WHEN COALESCE(c.min_players::integer, 0) <= $3 \
                 THEN 0 ELSE c.min_players::integer END AS player_tier, \
            COALESCE(c.id = COALESCE($1::text, r.id), FALSE) AS same_combo, \
            COALESCE(c.site = COALESCE($2::text, r.site), FALSE) AS same_site \
     FROM candidates c \
     JOIN class_penalties cp ON cp.id = c.id \
     LEFT JOIN recent r ON TRUE \
 ), \
 ranked AS ( \
     SELECT id, weight, class_decay, last_played, \
            ROW_NUMBER() OVER (ORDER BY last_played ASC NULLS FIRST, random()) AS rn, \
            COUNT(*) OVER () AS total \
     FROM eligible \
     WHERE (player_tier, same_combo, same_site) = ( \
         SELECT player_tier, same_combo, same_site \
         FROM eligible \
         ORDER BY player_tier, same_combo, same_site \
         LIMIT 1 \
     ) \
 ) \
 SELECT id \
 FROM ranked \
 WHERE rn <= (total + 1) / 2 OR last_played IS NULL \
 ORDER BY -LN(GREATEST(random(), 1e-12)) / (weight * class_decay) \
 LIMIT 1";

async fn pick_next_combo_id(
    database: &DatabaseConnection,
    current_combo_id: Option<String>,
    current_site: Option<String>,
    player_count: i32,
) -> anyhow::Result<Option<String>> {
    let row = PickedCombo::find_by_statement(Statement::from_sql_and_values(
        DbBackend::Postgres,
        PICK_NEXT_COMBO_SQL,
        [
            current_combo_id.into(),
            current_site.into(),
            player_count.into(),
        ],
    ))
    .one(database)
    .await?;
    Ok(row.map(|picked| picked.id))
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
                    entry: VehicleEntry {
                        vehicle: zv.vehicle_id.0,
                        name: zv.display_name(names.get(&zv.vehicle_id).map(String::as_str)),
                        class: zv.class.clone(),
                        handicap: zv.handicap(),
                        tyres: zv.tyres.clone(),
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

    fn combo_entry(
        id: &str,
        vehicle: Vehicle,
        handicap: Handicap,
        class: Option<&str>,
    ) -> ZincComboEntry {
        ZincComboEntry {
            zinc_vehicle_id: id.into(),
            entry: VehicleEntry {
                vehicle,
                class: class.map(str::to_owned),
                handicap,
                ..VehicleEntry::unrestricted(vehicle)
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
            let combo = loaded
                .to_zinc_combo(Duration::from_secs(30), Duration::from_secs(120))
                .unwrap();
            assert_eq!(combo.config.vehicles.len(), 2);
            assert!(
                combo
                    .config
                    .vehicles
                    .iter()
                    .all(|entry| entry.handicap.is_none())
            );
            assert_eq!(combo.meta.entries, loaded.entries);
        }
    }

    #[test]
    fn resolve_entry_matches_single_and_multi_variant_vehicles() {
        let meta = ZincComboMeta {
            combo_id: "aston-cadet".into(),
            display_name: "Aston Cadet".into(),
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
        // Stricter-than-configured handicap resolves to the tightest matching variant.
        assert_eq!(
            meta.resolve_entry(Vehicle::Fxo, Some(Handicap::new(0, 30)))
                .map(|e| (e.zinc_vehicle_id.as_str(), e.class())),
            Some(("fxo3", Some("Class B")))
        );
        assert_eq!(
            meta.resolve_entry(Vehicle::Fxo, Some(Handicap::new(0, 10)))
                .map(|e| (e.zinc_vehicle_id.as_str(), e.class())),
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
    async fn rotation_carries_seeded_vehicle_setup_and_tyres(
        pool: sqlx::PgPool,
    ) -> anyhow::Result<()> {
        let database = SqlxPostgresConnector::from_sqlx_postgres_pool(pool);
        lfsplanet_core::catalogue::fixtures::tracks(&database).await?;
        lfsplanet_core::catalogue::fixtures::vehicles(&database).await?;
        let vehicles = catalogue::SourceVehicles {
            source: "vehicles.yaml".into(),
            definition: serde_saphyr::from_str(
                "classes:\n  - name: Starter\n    vehicles:\n      - vehicle: UF1\n        tyres: [RoadNormal, RoadSuper]\n",
            )?,
        };
        let track = catalogue::SourceTrack {
            source: "so1.yaml".into(),
            definition: serde_saphyr::from_str("track: SO1\n")?,
        };
        let combo = catalogue::SourceCombo {
            source: "so1.yaml".into(),
            definition: serde_saphyr::from_str(
                "track: so1\nlength: { laps: 3 }\nvehicles: [uf1]\n",
            )?,
        };
        let tx = database.begin().await?;
        catalogue::apply(&tx, &[vehicles], &[track], &[combo]).await?;
        tx.commit().await?;
        let rotation = DbRotation::new(database, Duration::from_secs(30), Duration::from_secs(120));
        let rotated = rotation
            .next_combo(None, None, 0)
            .await
            .expect("seeded combo rotates");
        let meta = &rotated.meta;
        assert_eq!(
            meta.entries[0].entry.tyres.names(),
            ["RoadNormal", "RoadSuper"]
        );
        assert_eq!(meta.entries[0].entry.name.as_deref(), Some("UF 1000"));
        Ok(())
    }

    #[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
    #[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
    async fn pick_next_combo_respects_min_players_recency_site_and_zero_weight(
        pool: sqlx::PgPool,
    ) -> anyhow::Result<()> {
        let database = SqlxPostgresConnector::from_sqlx_postgres_pool(pool);
        lfsplanet_core::catalogue::fixtures::tracks(&database).await?;
        lfsplanet_core::catalogue::fixtures::vehicles(&database).await?;
        let vehicles = catalogue::SourceVehicles {
            source: "vehicles.yaml".into(),
            definition: serde_saphyr::from_str(
                "classes:\n  - name: Starter\n    vehicles:\n      - vehicle: UF1\n",
            )?,
        };
        let tracks = [
            ("as1.yaml", "track: AS1\n"),
            ("as3.yaml", "track: AS3\n"),
            ("bl1.yaml", "track: BL1\n"),
            ("fe1.yaml", "track: FE1\n"),
            ("so1.yaml", "track: SO1\n"),
        ]
        .into_iter()
        .map(|(source, yaml)| -> anyhow::Result<_> {
            Ok(catalogue::SourceTrack {
                source: source.into(),
                definition: serde_saphyr::from_str(yaml)?,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
        let combos = [
            (
                "as1.yaml",
                "track: as1\nlength: { laps: 3 }\nvehicles: [uf1]\n",
            ),
            (
                "as3.yaml",
                "track: as3\nlength: { laps: 3 }\nvehicles: [uf1]\n",
            ),
            (
                "bl1.yaml",
                "track: bl1\nlength: { laps: 3 }\nvehicles: [uf1]\n",
            ),
            (
                "fe1.yaml",
                "track: fe1\nlength: { laps: 3 }\nvehicles: [uf1]\nmin_players: 4\n",
            ),
            (
                "so1.yaml",
                "track: so1\nlength: { laps: 3 }\nvehicles: [uf1]\nweight: 0\n",
            ),
        ]
        .into_iter()
        .map(|(source, yaml)| -> anyhow::Result<_> {
            Ok(catalogue::SourceCombo {
                source: source.into(),
                definition: serde_saphyr::from_str(yaml)?,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
        let tx = database.begin().await?;
        catalogue::apply(&tx, &[vehicles], &tracks, &combos).await?;
        tx.commit().await?;

        // At 1 player, fe1 (min_players: 4) and so1 (weight: 0) are excluded.
        // Avoiding as1 (site AS) also avoids as3 (same site), leaving only bl1.
        for _ in 0..10 {
            let picked =
                pick_next_combo_id(&database, Some("as1".into()), Some("AS".into()), 1).await?;
            assert_eq!(picked.as_deref(), Some("bl1"));
        }

        // At 4 players avoiding bl1 (site BL), only as1, as3, fe1 are eligible;
        // none of them is so1 (weight: 0) or bl1.
        for _ in 0..20 {
            let picked =
                pick_next_combo_id(&database, Some("bl1".into()), Some("BL".into()), 4).await?;
            assert!(matches!(picked.as_deref(), Some("as1" | "as3" | "fe1")));
        }

        Ok(())
    }

    #[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
    #[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
    async fn pick_next_combo_softly_avoids_repeating_recent_class(
        pool: sqlx::PgPool,
    ) -> anyhow::Result<()> {
        let database = SqlxPostgresConnector::from_sqlx_postgres_pool(pool);
        lfsplanet_core::catalogue::fixtures::tracks(&database).await?;
        lfsplanet_core::catalogue::fixtures::vehicles(&database).await?;
        let vehicles = catalogue::SourceVehicles {
            source: "vehicles.yaml".into(),
            definition: serde_saphyr::from_str(
                "classes:\n  - name: TBO\n    vehicles:\n      - vehicle: XRT\n  - name: GTR\n    vehicles:\n      - vehicle: FZR\n",
            )?,
        };
        let tracks = [
            ("as1.yaml", "track: AS1\n"),
            ("bl1.yaml", "track: BL1\n"),
            ("fe1.yaml", "track: FE1\n"),
        ]
        .into_iter()
        .map(|(source, yaml)| -> anyhow::Result<_> {
            Ok(catalogue::SourceTrack {
                source: source.into(),
                definition: serde_saphyr::from_str(yaml)?,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
        let combos = [
            (
                "as1-tbo.yaml",
                "track: as1\nlength: { laps: 3 }\nclasses: [TBO]\n",
            ),
            (
                "bl1-tbo.yaml",
                "track: bl1\nlength: { laps: 3 }\nclasses: [TBO]\n",
            ),
            (
                "fe1-gtr.yaml",
                "track: fe1\nlength: { laps: 3 }\nclasses: [GTR]\n",
            ),
        ]
        .into_iter()
        .map(|(source, yaml)| -> anyhow::Result<_> {
            Ok(catalogue::SourceCombo {
                source: source.into(),
                definition: serde_saphyr::from_str(yaml)?,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
        let tx = database.begin().await?;
        catalogue::apply(&tx, &[vehicles], &tracks, &combos).await?;
        tx.commit().await?;

        // Coming off as1-tbo, fe1-gtr (weight 1.0) should heavily outdraw
        // bl1-tbo (weight 0.15), while bl1-tbo remains possible (not banned).
        let mut gtr_picks = 0_u32;
        for _ in 0..200 {
            let picked =
                pick_next_combo_id(&database, Some("as1-tbo".into()), Some("AS".into()), 4).await?;
            if picked.as_deref() == Some("fe1-gtr") {
                gtr_picks += 1;
            }
        }
        assert!(
            gtr_picks > 140,
            "expected fresh GTR class to dominate over repeated TBO, got {gtr_picks}/200"
        );
        Ok(())
    }
}
