//! Checks the configured tracks and vehicles against the catalogue before
//! ZINC connects, so a typo fails at startup rather than mid-rotation, and
//! everything ZINC later records can reference them.

use std::collections::BTreeSet;

use anyhow::ensure;
use lfsplanet_core::{models, track_id::TrackId, vehicle_id::VehicleId};
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, QuerySelect};

use crate::ZincSettings;

/// Fail unless every track and vehicle in `settings` is in the catalogue.
pub async fn check(database: &DatabaseConnection, settings: &ZincSettings) -> anyhow::Result<()> {
    let tracks: BTreeSet<String> = settings.tracks().map(|track| track.to_string()).collect();
    let found: Vec<TrackId> = models::track::Entity::find()
        .select_only()
        .column(models::track::Column::Id)
        .filter(models::track::Column::Id.is_in(settings.tracks().map(TrackId)))
        .into_tuple()
        .all(database)
        .await?;
    let found: BTreeSet<String> = found.iter().map(ToString::to_string).collect();
    let missing_tracks: Vec<&str> = tracks.difference(&found).map(String::as_str).collect();

    let vehicles: BTreeSet<String> = settings
        .vehicles()
        .map(|vehicle| vehicle.to_string())
        .collect();
    let found: Vec<VehicleId> = models::vehicle::Entity::find()
        .select_only()
        .column(models::vehicle::Column::Id)
        .filter(models::vehicle::Column::Id.is_in(settings.vehicles().map(VehicleId)))
        .into_tuple()
        .all(database)
        .await?;
    let found: BTreeSet<String> = found.iter().map(ToString::to_string).collect();
    let missing_vehicles: Vec<&str> = vehicles.difference(&found).map(String::as_str).collect();

    ensure!(
        missing_tracks.is_empty() && missing_vehicles.is_empty(),
        "zinc settings name {}{}{} missing from the catalogue; seed them, or run \
         `lfsplanet vehicles sync` for mods",
        list("track", &missing_tracks),
        if missing_tracks.is_empty() || missing_vehicles.is_empty() {
            ""
        } else {
            " and "
        },
        list("vehicle", &missing_vehicles),
    );
    Ok(())
}

fn list(kind: &str, ids: &[&str]) -> String {
    match ids {
        [] => String::new(),
        [id] => format!("{kind} {id}"),
        ids => format!("{kind}s {}", ids.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{race_length::RaceLength, settings::ComboSettings};
    use insim::core::vehicle::Vehicle;
    use sea_orm::SqlxPostgresConnector;

    fn settings(track: &str, vehicles: &[Vehicle]) -> ZincSettings {
        ZincSettings {
            licences: vec![vec![Vehicle::Uf1]],
            combos: vec![ComboSettings {
                name: None,
                track: track.parse().unwrap(),
                layout: None,
                length: RaceLength::Laps(3),
                wind: 0,
                start: crate::settings::StartSetting::default(),
                must_pit: false,
                vehicles: vehicles.to_vec(),
                times: Vec::new(),
                races: 1,
            }],
            ..ZincSettings::default()
        }
    }

    #[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
    #[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
    async fn missing_tracks_and_vehicles_are_named(pool: sqlx::PgPool) -> anyhow::Result<()> {
        let database = SqlxPostgresConnector::from_sqlx_postgres_pool(pool);
        lfsplanet_core::catalogue::fixtures::tracks(&database).await?;
        lfsplanet_core::catalogue::fixtures::vehicles(&database).await?;

        check(&database, &settings("BL1", &[Vehicle::Xfg])).await?;

        let message = check(
            &database,
            &settings("BL1", &[Vehicle::Xfg, Vehicle::Mod(0x1D_FF72)]),
        )
        .await
        .unwrap_err()
        .to_string();
        assert!(message.contains("vehicle 1DFF72 missing"), "{message}");
        assert!(!message.contains("track"), "{message}");
        Ok(())
    }
}
