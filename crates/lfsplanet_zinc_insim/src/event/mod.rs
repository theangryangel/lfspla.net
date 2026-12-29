//! Special-event Kitcar services and control commands.
//!
//! [`control`] runs permanently on [`insim_extra::kitcar::Host`] and handles
//! admin `!event` commands (`start`, `end`, `status`, `list`), forwarding them
//! to the supervisor loop in [`super`]. Each [`EventConfig`] variant maps to
//! its own isolated Kitcar service module (currently [`endurance`]).

pub(crate) mod control;
pub(crate) mod endurance;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};

use anyhow::{anyhow, ensure};
use insim::insim::RaceLaps;
use insim_extra::{
    director::{AllowedVehicle, DirectorConfig, Layout},
    kitcar::{Host, host::ServiceHandle},
};
use lfsplanet_core::{models as core_models, vehicle_id::VehicleId};
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};
use time::OffsetDateTime;

use super::rotation::{ZincCombo, ZincComboEntry, ZincComboMeta};
use crate::director::{to_time_of_day, vehicle_handicap};
use lfsplanet_zinc::{
    models::{
        EventConfig, event as zinc_event,
        stats::{EventStanding, event_standings},
        track as zinc_track,
    },
    safety::SafetyMode,
};

/// Admin control commands sent from [`control`] to the supervisor loop.
#[derive(Debug, Clone)]
pub(crate) enum SupervisorCommand {
    StartEvent {
        id: String,
        ucid: insim::identifiers::ConnectionId,
    },
    EndEvent {
        ucid: insim::identifiers::ConnectionId,
    },
    Status {
        ucid: insim::identifiers::ConnectionId,
    },
    List {
        ucid: insim::identifiers::ConnectionId,
    },
    ToggleIdle {
        ucid: insim::identifiers::ConnectionId,
    },
}

/// Load the Practice-mode [`ZincCombo`] for `event`.
pub(crate) async fn load_venue(
    database: &DatabaseConnection,
    event_id: &str,
    config: &EventConfig,
) -> anyhow::Result<ZincCombo> {
    match config {
        EventConfig::Endurance { .. } => load_endurance_venue(database, event_id, config).await,
    }
}

/// Start the Kitcar service matching `event`'s [`EventConfig`] on `host`.
pub(crate) async fn start_service(
    host: &Host,
    event: zinc_event::Model,
    config: &EventConfig,
    venue: ZincCombo,
    database: DatabaseConnection,
) -> anyhow::Result<ServiceHandle> {
    match config {
        EventConfig::Endurance { .. } => Ok(host
            .start(endurance::router(endurance::Endurance::new(
                event, venue, database,
            )))
            .await?),
    }
}

/// Mark `event` as finished at `now` and return the final standings from
/// `zinc_event_lap`. Idempotent: keeps `active = true` until `!event end`.
pub(crate) async fn finish_event(
    database: &DatabaseConnection,
    event_id: &str,
    now: OffsetDateTime,
) -> anyhow::Result<Vec<EventStanding>> {
    let _ = zinc_event::Model::mark_finished(database, event_id, now).await?;
    let standings = event_standings(database, event_id).await?;
    tracing::info!(
        event = event_id,
        drivers = standings.len(),
        "marked special event finished"
    );
    Ok(standings)
}

/// Resolve an endurance event's `zinc_track` and materialized `zinc_event_vehicle`
/// rows into a Practice-mode [`ZincCombo`].
async fn load_endurance_venue(
    database: &DatabaseConnection,
    event_id: &str,
    config: &EventConfig,
) -> anyhow::Result<ZincCombo> {
    let EventConfig::Endurance {
        track, wind, time, ..
    } = config;

    let zt = zinc_track::Entity::find_by_id(track)
        .one(database)
        .await?
        .ok_or_else(|| anyhow!("event '{event_id}' references missing zinc_track '{track}'"))?;

    let fallback_track_name = core_models::track::Entity::find_by_id(zt.track_id)
        .one(database)
        .await?
        .map(|row| row.name);

    let entries = load_event_vehicles(database, event_id).await?;
    ensure!(
        !entries.is_empty(),
        "event '{event_id}' has no materialized zinc_event_vehicle rows; re-seed the zinc catalogue"
    );

    let time = time.map(to_time_of_day);

    let mut seen = HashSet::new();
    let allowed: Vec<AllowedVehicle> = entries
        .iter()
        .filter(|entry| seen.insert(entry.vehicle))
        .map(|entry| AllowedVehicle::new(entry.vehicle))
        .collect();

    let mut director = DirectorConfig::untimed(zt.track_id.0)
        .laps(RaceLaps::Practice)
        .vehicles(allowed)
        .time(time)
        .wind(*wind);
    if let Some(layout) = &zt.layout {
        director = director.layout(Layout::Axload(layout.clone()));
    }

    let display_name = zt
        .name
        .or(fallback_track_name)
        .unwrap_or_else(|| director.track.to_string());

    Ok(ZincCombo {
        config: director,
        meta: ZincComboMeta {
            combo_id: event_id.to_owned(),
            display_name,
            author: zt.author,
            safety_mode: SafetyMode::Suspended,
            entries,
        },
    })
}

async fn load_event_vehicles(
    database: &DatabaseConnection,
    event_id: &str,
) -> anyhow::Result<Vec<ZincComboEntry>> {
    let resolved = zinc_event::load_vehicles(database, &[event_id.to_owned()])
        .await?
        .remove(event_id)
        .unwrap_or_default();
    let vehicle_ids: Vec<VehicleId> = resolved.iter().map(|e| e.vehicle.vehicle_id).collect();
    let core_names: HashMap<VehicleId, String> = if vehicle_ids.is_empty() {
        HashMap::new()
    } else {
        core_models::vehicle::Entity::find()
            .filter(core_models::vehicle::Column::Id.is_in(vehicle_ids))
            .all(database)
            .await?
            .into_iter()
            .map(|v| (v.id, v.name))
            .collect()
    };

    Ok(resolved
        .into_iter()
        .map(|entry| {
            let name = core_names.get(&entry.vehicle.vehicle_id).cloned();
            ZincComboEntry {
                zinc_vehicle_id: entry.vehicle.id,
                vehicle: entry.vehicle.vehicle_id.0,
                name,
                class: entry.class_name,
                handicap: vehicle_handicap(&entry.vehicle),
                tyres: entry.vehicle.tyres,
            }
        })
        .collect())
}
