//! One completed lap recorded during a special event.

use sea_orm::{
    ActiveValue::{NotSet, Set},
    ConnectionTrait, DbErr, EntityTrait,
    entity::prelude::*,
};
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "zinc_event_lap")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    pub event_id: String,
    pub player_id: i64,
    pub zinc_vehicle_id: i64,
    pub lap_time_ms: i64,
    pub recorded_at: TimeDateTimeWithTimeZone,
}

impl ActiveModelBehavior for ActiveModel {}

impl Model {
    /// Append a completed lap for `player_id` during `event_id`.
    pub async fn record(
        db: &impl ConnectionTrait,
        event_id: &str,
        player_id: i64,
        zinc_vehicle_id: i64,
        lap_time_ms: i64,
        recorded_at: OffsetDateTime,
    ) -> Result<Self, DbErr> {
        Entity::insert(ActiveModel {
            id: NotSet,
            event_id: Set(event_id.to_owned()),
            player_id: Set(player_id),
            zinc_vehicle_id: Set(zinc_vehicle_id),
            lap_time_ms: Set(lap_time_ms),
            recorded_at: Set(recorded_at),
        })
        .exec_with_returning(db)
        .await
    }
}
