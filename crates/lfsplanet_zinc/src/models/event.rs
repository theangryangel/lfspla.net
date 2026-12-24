//! Special events (e.g. 24h drop-in endurance) that temporarily take over
//! the ZINC server when started by an admin.

use std::collections::{HashMap, HashSet};

use anyhow::{Context, anyhow, ensure};
use insim::core::vehicle::Vehicle;
use sea_orm::{
    ActiveValue::Set, ColumnTrait, ConnectionTrait, DbErr, EntityTrait, QueryFilter, QueryOrder,
    entity::prelude::*,
};
use serde::{Deserialize, Serialize};
use time::{Duration, OffsetDateTime};

use super::{combo::ResolvedComboVehicle, event_vehicle, vehicle as zinc_vehicle};
use crate::combo_config::TimeSetting;

/// Tagged configuration for a special event, stored as JSONB on `zinc_event`.
///
/// Each variant carries only the parameters that format requires, so adding new
/// event formats does not require database migrations.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "format", rename_all = "snake_case", deny_unknown_fields)]
pub enum EventConfig {
    /// Drop-in endurance in Practice mode; most total laps within `hours` wins.
    Endurance {
        /// Seeded `zinc_track.id` slug (e.g. `scawens-rt`, `ky2`).
        track: String,
        /// Duration in hours (`1..=48`).
        hours: u8,
        /// `zinc_vehicle_class.name` entries (optionally filtered by `vehicles`).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        classes: Vec<String>,
        /// Explicit LFS vehicle codes (subset of `classes`, or standalone when
        /// `classes` is empty).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        vehicles: Vec<Vehicle>,
        /// Wind strength (`0` for none).
        #[serde(default)]
        wind: u8,
        /// Optional time-of-day setting (e.g. `live` or `{ set: { at: "14:00", speed: 1 } }`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        time: Option<TimeSetting>,
    },
}

impl EventConfig {
    /// Short format name for logs and chat output.
    pub fn format_name(&self) -> &'static str {
        match self {
            Self::Endurance { .. } => "endurance",
        }
    }

    /// Scheduled duration of this event.
    pub fn duration(&self) -> Duration {
        match self {
            Self::Endurance { hours, .. } => Duration::hours(i64::from(*hours)),
        }
    }

    /// Normalize trimmed fields before persisting.
    #[must_use]
    pub fn normalized(&self) -> Self {
        match self {
            Self::Endurance {
                track,
                hours,
                classes,
                vehicles,
                wind,
                time,
            } => Self::Endurance {
                track: track.trim().to_owned(),
                hours: *hours,
                classes: classes.iter().map(|s| s.trim().to_owned()).collect(),
                vehicles: vehicles.clone(),
                wind: *wind,
                time: *time,
            },
        }
    }
}

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "zinc_event")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: String,
    pub name: String,
    pub config: Json,
    pub active: bool,
    pub scheduled_at: Option<TimeDateTimeWithTimeZone>,
    pub started_at: Option<TimeDateTimeWithTimeZone>,
    pub ends_at: Option<TimeDateTimeWithTimeZone>,
    pub finished_at: Option<TimeDateTimeWithTimeZone>,
}

impl ActiveModelBehavior for ActiveModel {}

impl Model {
    /// Deserialize the stored JSONB configuration into an [`EventConfig`].
    pub fn parsed_config(&self) -> anyhow::Result<EventConfig> {
        serde_json::from_value(self.config.clone())
            .with_context(|| format!("invalid event config for '{}'", self.id))
    }

    /// The currently active event, if any.
    pub async fn find_active(db: &impl ConnectionTrait) -> Result<Option<Self>, DbErr> {
        Entity::find().filter(Column::Active.eq(true)).one(db).await
    }

    /// Look up an event by slug/id.
    pub async fn find_by_slug(db: &impl ConnectionTrait, id: &str) -> Result<Option<Self>, DbErr> {
        let slug = id.trim().to_ascii_lowercase();
        if slug.is_empty() {
            return Ok(None);
        }
        Entity::find_by_id(slug).one(db).await
    }

    /// List all defined events, ordered by id.
    pub async fn list_all(db: &impl ConnectionTrait) -> Result<Vec<Self>, DbErr> {
        Entity::find().order_by_asc(Column::Id).all(db).await
    }

    /// Activate an event starting at `now`. Fails if another event is active,
    /// if the event does not exist, or if it has already finished.
    pub async fn activate(
        db: &impl ConnectionTrait,
        id: &str,
        now: OffsetDateTime,
    ) -> anyhow::Result<Self> {
        let slug = id.trim().to_ascii_lowercase();
        ensure!(
            !slug.is_empty(),
            "specify an event id, e.g. !event start 24h"
        );
        if let Some(current) = Self::find_active(db).await? {
            return Err(anyhow!(
                "event '{}' is already active; run !event end first",
                current.id
            ));
        }
        let event = Entity::find_by_id(&slug)
            .one(db)
            .await?
            .ok_or_else(|| anyhow!("unknown event '{slug}'"))?;
        ensure!(
            event.finished_at.is_none(),
            "event '{slug}' has already finished"
        );
        let config = event.parsed_config()?;
        let ends_at = now + config.duration();
        let mut active: ActiveModel = event.into();
        active.active = Set(true);
        active.started_at = Set(Some(now));
        active.ends_at = Set(Some(ends_at));
        Ok(active.update(db).await?)
    }

    /// Mark an event as finished at `now` (keeping `active` unchanged so the
    /// server stays in post-event state until `!event end`). Idempotent.
    pub async fn mark_finished(
        db: &impl ConnectionTrait,
        id: &str,
        now: OffsetDateTime,
    ) -> Result<Option<Self>, DbErr> {
        let Some(event) = Entity::find_by_id(id).one(db).await? else {
            return Ok(None);
        };
        if event.finished_at.is_some() {
            return Ok(Some(event));
        }
        let mut active: ActiveModel = event.into();
        active.finished_at = Set(Some(now));
        Ok(Some(active.update(db).await?))
    }

    /// Deactivate an active event (triggered by `!event end`).
    pub async fn deactivate(db: &impl ConnectionTrait, id: &str) -> Result<Option<Self>, DbErr> {
        let Some(event) = Entity::find_by_id(id).one(db).await? else {
            return Ok(None);
        };
        let mut active: ActiveModel = event.into();
        active.active = Set(false);
        Ok(Some(active.update(db).await?))
    }
}

/// Load materialized allowed `zinc_vehicle` entries for each event in
/// `event_ids` from `zinc_event_vehicle`.
pub async fn load_vehicles(
    database: &impl ConnectionTrait,
    event_ids: &[String],
) -> Result<HashMap<String, Vec<ResolvedComboVehicle>>, DbErr> {
    if event_ids.is_empty() {
        return Ok(HashMap::new());
    }

    let rows = event_vehicle::Entity::find()
        .filter(event_vehicle::Column::EventId.is_in(event_ids.iter().cloned()))
        .order_by_asc(event_vehicle::Column::ClassName)
        .order_by_asc(event_vehicle::Column::ZincVehicleId)
        .all(database)
        .await?;

    let vehicle_ids: HashSet<i64> = rows.iter().map(|r| r.zinc_vehicle_id).collect();
    let vehicles: HashMap<i64, zinc_vehicle::Model> = if vehicle_ids.is_empty() {
        HashMap::new()
    } else {
        zinc_vehicle::Entity::find()
            .filter(zinc_vehicle::Column::Id.is_in(vehicle_ids))
            .all(database)
            .await?
            .into_iter()
            .map(|row| (row.id, row))
            .collect()
    };

    let mut resolved: HashMap<String, Vec<ResolvedComboVehicle>> = HashMap::new();
    for row in rows {
        if let Some(vehicle) = vehicles.get(&row.zinc_vehicle_id) {
            resolved
                .entry(row.event_id)
                .or_default()
                .push(ResolvedComboVehicle {
                    vehicle: vehicle.clone(),
                    class_name: row.class_name,
                });
        }
    }
    Ok(resolved)
}
