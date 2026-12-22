//! Database-backed combo rotation driven by recent `zinc_round` history.
//!
//! Each `next` queries rotatable `zinc_combo` rows (`weight > 0`, joined with
//! `zinc_track`, `track`, and `zinc_vehicle`) alongside each combo's latest
//! `ended_at` from `zinc_round`. Newly seeded, edited, or disabled combos take
//! effect on the next rotation without restarting ZINC, and recency survives
//! restarts.
//!
//! From the eligible pool (excluding the active combo and avoiding the same
//! LFS track site when possible), the least-recently-played half (with
//! never-played combos first) is drawn by `weight`, scaled down by a soft
//! class-recency decay across the last four distinct combos so back-to-back
//! same-class repeats stay rare without outright banning them. For lobby
//! votes, [`DbRotation::next_ballot`] picks one combo in the active class and
//! the remaining slots from distinct other classes.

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

use crate::{
    models::{combo, track as zinc_track, vehicle as zinc_vehicle},
    safety::SafetyMode,
};

/// One allowed ZINC vehicle variant on the active combo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ZincComboEntry {
    pub(crate) zinc_vehicle_id: i64,
    pub(crate) vehicle: Vehicle,
    pub(crate) name: Option<String>,
    pub(crate) class: Option<String>,
    pub(crate) handicap: Handicap,
    pub(crate) tyres: crate::tyres::TyreChoices,
}

impl ZincComboEntry {
    #[cfg(test)]
    pub(crate) fn unrestricted(zinc_vehicle_id: i64, vehicle: Vehicle) -> Self {
        Self {
            zinc_vehicle_id,
            vehicle,
            name: None,
            class: None,
            handicap: Handicap::default(),
            tyres: crate::tyres::TyreChoices::default(),
        }
    }

    pub(crate) fn class(&self) -> Option<&str> {
        self.class.as_deref()
    }

    /// True if running `actual` satisfies this entry's minimum restrictions.
    pub(crate) fn satisfied_by(&self, actual: Handicap) -> bool {
        actual.mass >= self.handicap.mass
            && actual.intake_restriction >= self.handicap.intake_restriction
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
    /// Primary vehicle class of this combo, if any entry belongs to a class.
    pub(crate) fn primary_class(&self) -> Option<&str> {
        self.entries.iter().find_map(ZincComboEntry::class)
    }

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
        let mut matches = self.entries.iter().filter(|e| e.vehicle == vehicle);
        let first = matches.next()?;
        if matches.next().is_none() && handicap.is_none() {
            return Some(first);
        }
        let actual = handicap?;
        let all = || self.entries.iter().filter(|e| e.vehicle == vehicle);
        if let Some(exact) = all().find(|e| e.handicap == actual) {
            return Some(exact);
        }
        // Pick the most-restricted entry that the driver's actual handicap
        // satisfies (tightest fit to what they actually ran).
        all()
            .filter(|e| e.satisfied_by(actual))
            .max_by_key(|e| (e.handicap.intake_restriction, e.handicap.mass))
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
            .filter(|entry| seen.insert(entry.vehicle))
            .map(|entry| AllowedVehicle::new(entry.vehicle))
            .collect();

        let config = self
            .combo
            .to_director_config(&self.track, combo_vehicles)?
            .practice(practice_duration)
            .auto_end(restart_after, None);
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
        let chosen = pick_next_combo(
            &self.database,
            current_combo_id,
            current_site,
            None,
            Vec::new(),
            Vec::new(),
            player_count,
        )
        .await
        .context("failed to pick next zinc combo from database")?
        .ok_or_else(|| anyhow!("no rotatable zinc combos in database"))?;
        let loaded = load_by_id(&self.database, &chosen.id)
            .await
            .context("failed to load selected zinc combo from database")?
            .ok_or_else(|| anyhow!("selected combo '{}' no longer exists", chosen.id))?;
        loaded.to_zinc_combo(self.practice_duration, self.restart_after)
    }

    /// Pick up to `count` distinct candidate combos for a lobby vote: the
    /// first prefers `current_class` (when present) so players can stick with
    /// similar vehicles, and the remaining slots prefer distinct classes
    /// different from `current_class` and from each other.
    pub(crate) async fn next_ballot(
        &self,
        current_combo_id: Option<String>,
        current_site: Option<String>,
        current_class: Option<String>,
        player_count: i32,
        count: usize,
    ) -> anyhow::Result<Vec<ZincCombo>> {
        let mut picked_ids = Vec::with_capacity(count);
        let mut exclude_classes = Vec::with_capacity(count);

        for slot in 0..count {
            let preferred_class = (slot == 0).then(|| current_class.clone()).flatten();
            let Some(picked) = pick_next_combo(
                &self.database,
                current_combo_id.clone(),
                current_site.clone(),
                preferred_class,
                exclude_classes.clone(),
                picked_ids.clone(),
                player_count,
            )
            .await
            .context("failed to pick ballot combo from database")?
            else {
                break;
            };
            picked_ids.push(picked.id);
            if slot == 0 {
                if let Some(class) = current_class.as_ref().or(picked.primary_class.as_ref()) {
                    exclude_classes.push(class.clone());
                }
            } else if let Some(class) = picked.primary_class
                && !exclude_classes.contains(&class)
            {
                exclude_classes.push(class);
            }
        }

        ensure!(
            !picked_ids.is_empty(),
            "no rotatable zinc combos in database"
        );
        let loaded = load_by_ids(&self.database, &picked_ids)
            .await
            .context("failed to load ballot zinc combos from database")?;
        loaded
            .into_iter()
            .map(|combo| combo.to_zinc_combo(self.practice_duration, self.restart_after))
            .collect()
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
    primary_class: Option<String>,
}

const PICK_NEXT_COMBO_SQL: &str = "WITH candidates AS ( \
     SELECT c.id, LEFT(t.track_id, 2) AS site, c.weight, c.min_players, \
            MAX(r.ended_at) AS last_played \
     FROM zinc_combo c \
     JOIN zinc_track t ON t.id = c.zinc_track_id \
     LEFT JOIN zinc_round r ON r.combo_id = c.id \
     WHERE c.enabled = TRUE AND c.weight > 0 AND NOT (c.id = ANY($6::text[])) \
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
     SELECT combo_id, class_name AS class FROM zinc_combo_class \
     UNION \
     SELECT combo_id, class_name AS class FROM zinc_combo_vehicle WHERE class_name IS NOT NULL \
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
            CASE WHEN $4::text IS NULL THEN FALSE \
                 ELSE NOT EXISTS ( \
                     SELECT 1 FROM combo_classes cc \
                     WHERE cc.combo_id = c.id AND cc.class = $4::text \
                 ) \
            END AS other_class, \
            CASE WHEN cardinality($5::text[]) = 0 THEN FALSE \
                 ELSE EXISTS ( \
                     SELECT 1 FROM combo_classes cc \
                     WHERE cc.combo_id = c.id AND cc.class = ANY($5::text[]) \
                 ) \
            END AS excluded_class, \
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
     WHERE (player_tier, same_combo, other_class, excluded_class, same_site) = ( \
         SELECT player_tier, same_combo, other_class, excluded_class, same_site \
         FROM eligible \
         ORDER BY player_tier, same_combo, other_class, excluded_class, same_site \
         LIMIT 1 \
     ) \
 ) \
 SELECT ranked.id, \
        (SELECT cc.class FROM combo_classes cc WHERE cc.combo_id = ranked.id ORDER BY cc.class LIMIT 1) AS primary_class \
 FROM ranked \
 WHERE rn <= (total + 1) / 2 OR last_played IS NULL \
 ORDER BY -LN(GREATEST(random(), 1e-12)) / (weight * class_decay) \
 LIMIT 1";

async fn pick_next_combo(
    database: &DatabaseConnection,
    current_combo_id: Option<String>,
    current_site: Option<String>,
    preferred_class: Option<String>,
    exclude_classes: Vec<String>,
    exclude_ids: Vec<String>,
    player_count: i32,
) -> anyhow::Result<Option<PickedCombo>> {
    let row = PickedCombo::find_by_statement(Statement::from_sql_and_values(
        DbBackend::Postgres,
        PICK_NEXT_COMBO_SQL,
        [
            current_combo_id.into(),
            current_site.into(),
            player_count.into(),
            preferred_class.into(),
            exclude_classes.into(),
            exclude_ids.into(),
        ],
    ))
    .one(database)
    .await?;
    Ok(row)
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
    Ok(load_by_ids(database, &[id.to_owned()]).await?.pop())
}

async fn load_by_ids(
    database: &DatabaseConnection,
    ids: &[String],
) -> anyhow::Result<Vec<LoadedCombo>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let models = combo::Entity::find()
        .filter(combo::Column::Id.is_in(ids.iter().cloned()))
        .all(database)
        .await?;
    let mut by_id: HashMap<String, LoadedCombo> = hydrate_combos(database, models)
        .await?
        .into_iter()
        .map(|loaded| (loaded.combo.id.clone(), loaded))
        .collect();
    Ok(ids.iter().filter_map(|id| by_id.remove(id)).collect())
}

async fn load_combo_entries(
    database: &DatabaseConnection,
    combo_ids: &[String],
) -> anyhow::Result<HashMap<String, Vec<ZincComboEntry>>> {
    let resolved = combo::load_vehicles(database, combo_ids).await?;
    let names = zinc_vehicle::catalogue_names(
        database,
        resolved
            .values()
            .flatten()
            .map(|entry| entry.vehicle.vehicle_id),
    )
    .await?;

    let mut entries_by_combo: HashMap<String, Vec<ZincComboEntry>> =
        HashMap::with_capacity(resolved.len());
    for (combo_id, vehicles) in resolved {
        let entries = vehicles
            .into_iter()
            .map(|item| {
                let zv = item.vehicle;
                ZincComboEntry {
                    zinc_vehicle_id: zv.id,
                    vehicle: zv.vehicle_id.0,
                    name: names.get(&zv.vehicle_id).cloned(),
                    class: item.class_name,
                    handicap: zv.handicap(),
                    tyres: zv.tyres,
                }
            })
            .collect();
        let _ = entries_by_combo.insert(combo_id, entries);
    }
    Ok(entries_by_combo)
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
    let mut entries_by_combo = load_combo_entries(database, &combo_ids).await?;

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
        id: i64,
        vehicle: Vehicle,
        handicap: Handicap,
        class: Option<&str>,
    ) -> ZincComboEntry {
        ZincComboEntry {
            class: class.map(str::to_owned),
            handicap,
            ..ZincComboEntry::unrestricted(id, vehicle)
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
                combo_entry(1, Vehicle::Fxo, Handicap::new(50, 25), None),
                combo_entry(2, Vehicle::Mod(123), Handicap::new(50, 25), None),
            ],
        };
        for shared in [false, true] {
            if shared {
                loaded
                    .entries
                    .push(combo_entry(3, Vehicle::Fxo, Handicap::NONE, None));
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
                combo_entry(1, Vehicle::Xfg, Handicap::default(), Some("Class C")),
                combo_entry(2, Vehicle::Fxo, Handicap::new(0, 25), Some("Class B")),
                combo_entry(3, Vehicle::Fxo, Handicap::default(), Some("Class A")),
            ],
        };

        // Single variant on the combo resolves even without observed handicap.
        assert_eq!(
            meta.resolve_entry(Vehicle::Xfg, None)
                .map(|e| e.zinc_vehicle_id),
            Some(1)
        );
        // Multi-variant resolves by exact handicap.
        assert_eq!(
            meta.resolve_entry(Vehicle::Fxo, Some(Handicap::new(0, 25)))
                .map(|e| (e.zinc_vehicle_id, e.class())),
            Some((2, Some("Class B")))
        );
        assert_eq!(
            meta.resolve_entry(Vehicle::Fxo, Some(Handicap::default()))
                .map(|e| (e.zinc_vehicle_id, e.class())),
            Some((3, Some("Class A")))
        );
        // Stricter-than-configured handicap resolves to the tightest matching variant.
        assert_eq!(
            meta.resolve_entry(Vehicle::Fxo, Some(Handicap::new(0, 30)))
                .map(|e| (e.zinc_vehicle_id, e.class())),
            Some((2, Some("Class B")))
        );
        assert_eq!(
            meta.resolve_entry(Vehicle::Fxo, Some(Handicap::new(0, 10)))
                .map(|e| (e.zinc_vehicle_id, e.class())),
            Some((3, Some("Class A")))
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
        let classes = catalogue::SourceClasses {
            source: "classes.yaml".into(),
            definition: serde_saphyr::from_str(
                "classes:\n  - name: Starter\n    vehicles:\n      - vehicle: UF1\n        tyres: [RoadNormal, RoadSuper]\n",
            )?,
        };
        let track = catalogue::SourceTrack {
            source: "so1.yaml".into(),
            definition: serde_saphyr::from_str(
                "track: SO1\ncombos:\n  - id: so1\n    class: Starter\n    length: { laps: 3 }\n",
            )?,
        };
        let tx = database.begin().await?;
        catalogue::apply(&tx, &[classes], &[track]).await?;
        tx.commit().await?;
        let rotation = DbRotation::new(database, Duration::from_secs(30), Duration::from_secs(120));
        let rotated = rotation
            .next_combo(None, None, 0)
            .await
            .expect("seeded combo rotates");
        let meta = &rotated.meta;
        assert_eq!(meta.entries[0].tyres.names(), ["RoadNormal", "RoadSuper"]);
        assert_eq!(meta.entries[0].name.as_deref(), Some("UF 1000"));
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
        let classes = catalogue::SourceClasses {
            source: "classes.yaml".into(),
            definition: serde_saphyr::from_str(
                "classes:\n  - name: Starter\n    vehicles:\n      - vehicle: UF1\n",
            )?,
        };
        let tracks = [
            ("as1.yaml", "track: AS1\ncombos:\n  - id: as1\n    class: Starter\n    length: { laps: 3 }\n"),
            ("as3.yaml", "track: AS3\ncombos:\n  - id: as3\n    class: Starter\n    length: { laps: 3 }\n"),
            ("bl1.yaml", "track: BL1\ncombos:\n  - id: bl1\n    class: Starter\n    length: { laps: 3 }\n"),
            ("fe1.yaml", "track: FE1\ncombos:\n  - id: fe1\n    class: Starter\n    length: { laps: 3 }\n    min_players: 4\n"),
            ("so1.yaml", "track: SO1\ncombos:\n  - id: so1\n    class: Starter\n    length: { laps: 3 }\n    weight: 0\n"),
        ]
        .into_iter()
        .map(|(source, yaml)| -> anyhow::Result<_> {
            Ok(catalogue::SourceTrack {
                source: source.into(),
                definition: serde_saphyr::from_str(yaml)?,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
        let tx = database.begin().await?;
        catalogue::apply(&tx, &[classes], &tracks).await?;
        tx.commit().await?;

        // At 1 player, fe1 (min_players: 4) and so1 (weight: 0) are excluded.
        // Avoiding as1 (site AS) also avoids as3 (same site), leaving only bl1.
        for _ in 0..10 {
            let picked = pick_next_combo(
                &database,
                Some("as1".into()),
                Some("AS".into()),
                None,
                Vec::new(),
                Vec::new(),
                1,
            )
            .await?
            .map(|p| p.id);
            assert_eq!(picked.as_deref(), Some("bl1"));
        }

        // At 4 players avoiding bl1 (site BL), only as1, as3, fe1 are eligible;
        // none of them is so1 (weight: 0) or bl1.
        for _ in 0..20 {
            let picked = pick_next_combo(
                &database,
                Some("bl1".into()),
                Some("BL".into()),
                None,
                Vec::new(),
                Vec::new(),
                4,
            )
            .await?
            .map(|p| p.id);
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
        let classes = catalogue::SourceClasses {
            source: "classes.yaml".into(),
            definition: serde_saphyr::from_str(
                "classes:\n  - name: TBO\n    vehicles:\n      - vehicle: XRT\n  - name: GTR\n    vehicles:\n      - vehicle: FZR\n",
            )?,
        };
        let tracks = [
            (
                "as1.yaml",
                "track: AS1\ncombos:\n  - class: TBO\n    length: { laps: 3 }\n",
            ),
            (
                "bl1.yaml",
                "track: BL1\ncombos:\n  - class: TBO\n    length: { laps: 3 }\n",
            ),
            (
                "fe1.yaml",
                "track: FE1\ncombos:\n  - class: GTR\n    length: { laps: 3 }\n",
            ),
        ]
        .into_iter()
        .map(|(source, yaml)| -> anyhow::Result<_> {
            Ok(catalogue::SourceTrack {
                source: source.into(),
                definition: serde_saphyr::from_str(yaml)?,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
        let tx = database.begin().await?;
        catalogue::apply(&tx, &[classes], &tracks).await?;
        tx.commit().await?;

        // preferred_class sticks to another combo in the same class when one
        // exists, and falls through instead of repeating the active combo when
        // no other combo exists in that class.
        for _ in 0..10 {
            let picked = pick_next_combo(
                &database,
                Some("as1-tbo".into()),
                Some("AS".into()),
                Some("TBO".into()),
                Vec::new(),
                Vec::new(),
                4,
            )
            .await?
            .map(|p| p.id);
            assert_eq!(picked.as_deref(), Some("bl1-tbo"));

            let fallback = pick_next_combo(
                &database,
                Some("fe1-gtr".into()),
                Some("FE".into()),
                Some("GTR".into()),
                Vec::new(),
                Vec::new(),
                4,
            )
            .await?
            .map(|p| p.id);
            assert!(matches!(fallback.as_deref(), Some("as1-tbo" | "bl1-tbo")));
        }

        // Coming off as1-tbo with no preferred class, fe1-gtr (weight 1.0)
        // should heavily outdraw bl1-tbo (weight 0.15), while bl1-tbo remains
        // possible (not banned).
        let mut gtr_picks = 0_u32;
        for _ in 0..200 {
            let picked = pick_next_combo(
                &database,
                Some("as1-tbo".into()),
                Some("AS".into()),
                None,
                Vec::new(),
                Vec::new(),
                4,
            )
            .await?
            .map(|p| p.id);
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

    #[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
    #[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
    async fn next_ballot_picks_one_same_class_and_two_different_classes(
        pool: sqlx::PgPool,
    ) -> anyhow::Result<()> {
        let database = SqlxPostgresConnector::from_sqlx_postgres_pool(pool);
        lfsplanet_core::catalogue::fixtures::tracks(&database).await?;
        lfsplanet_core::catalogue::fixtures::vehicles(&database).await?;
        let classes = catalogue::SourceClasses {
            source: "classes.yaml".into(),
            definition: serde_saphyr::from_str(
                "classes:\n  - name: TBO\n    vehicles:\n      - vehicle: XRT\n  - name: GTR\n    vehicles:\n      - vehicle: FZR\n  - name: Open\n    vehicles:\n      - vehicle: FOX\n",
            )?,
        };
        let tracks = [
            (
                "as1.yaml",
                "track: AS1\ncombos:\n  - id: as1-tbo\n    class: TBO\n    length: { laps: 3 }\n",
            ),
            (
                "bl1.yaml",
                "track: BL1\ncombos:\n  - id: bl1-tbo\n    class: TBO\n    length: { laps: 3 }\n",
            ),
            (
                "fe1.yaml",
                "track: FE1\ncombos:\n  - id: fe1-gtr\n    class: GTR\n    length: { laps: 3 }\n",
            ),
            (
                "so1.yaml",
                "track: SO1\ncombos:\n  - id: so1-open\n    class: Open\n    length: { laps: 3 }\n",
            ),
        ]
        .into_iter()
        .map(|(source, yaml)| -> anyhow::Result<_> {
            Ok(catalogue::SourceTrack {
                source: source.into(),
                definition: serde_saphyr::from_str(yaml)?,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
        let tx = database.begin().await?;
        catalogue::apply(&tx, &[classes], &tracks).await?;
        tx.commit().await?;

        let rotation = DbRotation::new(database, Duration::from_secs(30), Duration::from_secs(120));
        for _ in 0..10 {
            let ballot = rotation
                .next_ballot(
                    Some("as1-tbo".into()),
                    Some("AS".into()),
                    Some("TBO".into()),
                    4,
                    3,
                )
                .await?;
            assert_eq!(ballot.len(), 3);
            assert_eq!(ballot[0].meta.combo_id, "bl1-tbo");
            let other_ids: HashSet<&str> = ballot[1..]
                .iter()
                .map(|c| c.meta.combo_id.as_str())
                .collect();
            assert_eq!(other_ids, HashSet::from(["fe1-gtr", "so1-open"]));
        }
        Ok(())
    }
}
