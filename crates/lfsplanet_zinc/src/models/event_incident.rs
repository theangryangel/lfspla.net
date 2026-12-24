//! Something that happened to a player during a special event (mirroring
//! [`super::incident`], keyed by `event_id` instead of `round_id`).

use sea_orm::{ActiveValue::Set, QueryOrder, entity::prelude::*};
use time::OffsetDateTime;

use super::incident::IncidentKind;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "zinc_event_incident")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    pub event_id: String,
    pub player_id: i64,
    /// The other driver, for a collision with a human.
    pub other_player_id: Option<i64>,
    pub kind: IncidentKind,
    pub occurred_at: TimeDateTimeWithTimeZone,
    /// Metres per second, for contact.
    pub closing_speed: Option<f32>,
    /// Anything else worth keeping, such as the penalty given or object hit.
    pub detail: Option<Json>,
}

impl ActiveModelBehavior for ActiveModel {}

/// Parameters for inserting a [`Model`].
#[derive(Debug, Clone)]
pub struct NewEventIncident {
    pub event_id: String,
    pub player_id: i64,
    pub other_player_id: Option<i64>,
    pub kind: IncidentKind,
    pub occurred_at: OffsetDateTime,
    pub closing_speed: Option<f32>,
    pub detail: Option<Json>,
}

impl Model {
    /// Append one incident row for an active special event.
    pub async fn record(
        database: &DatabaseConnection,
        incident: NewEventIncident,
    ) -> Result<Self, DbErr> {
        ActiveModel {
            event_id: Set(incident.event_id),
            player_id: Set(incident.player_id),
            other_player_id: Set(incident.other_player_id),
            kind: Set(incident.kind),
            occurred_at: Set(incident.occurred_at),
            closing_speed: Set(incident.closing_speed),
            detail: Set(incident.detail),
            ..Default::default()
        }
        .insert(database)
        .await
    }

    /// Load all incidents recorded for `event_id`, newest first.
    pub async fn for_event(
        database: &DatabaseConnection,
        event_id: &str,
    ) -> Result<Vec<Self>, DbErr> {
        Entity::find()
            .filter(Column::EventId.eq(event_id))
            .order_by_desc(Column::OccurredAt)
            .order_by_desc(Column::Id)
            .all(database)
            .await
    }
}
