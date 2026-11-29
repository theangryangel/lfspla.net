//! One race, written once it had results.

use lfsplanet_core::track_id::TrackId;
use sea_orm::entity::prelude::*;

use crate::race_length::RaceLength;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "zinc_round")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    pub track_id: TrackId,
    /// The layout loaded when the race started, if any.
    pub layout: Option<String>,
    pub race_length_kind: String,
    pub race_length: Option<i32>,
    pub started_at: TimeDateTimeWithTimeZone,
    pub ended_at: TimeDateTimeWithTimeZone,
}

impl ActiveModelBehavior for ActiveModel {}

impl Model {
    /// The race length, or `None` if the stored columns don't make one.
    pub fn race_length(&self) -> Option<RaceLength> {
        RaceLength::from_columns(&self.race_length_kind, self.race_length)
    }
}
