//! One player's race in a round.

use lfsplanet_core::vehicle_id::VehicleId;
use sea_orm::entity::prelude::*;
use serde::Serialize;
use utoipa::ToSchema;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "zinc_round_entry")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub round_id: i64,
    #[sea_orm(primary_key, auto_increment = false)]
    pub player_id: i64,
    pub vehicle_id: VehicleId,
    /// The `zinc_vehicle` ladder variant used, if matched against the combo.
    pub zinc_vehicle_id: Option<String>,
    /// Snapshot of the per-combo class label at race time, if any.
    pub class: Option<String>,
    /// Classified position within `class` (from 1), if classified and classed.
    pub class_position: Option<i16>,
    /// From 1, once LFS has set the grid.
    pub grid_position: Option<i16>,
    pub status: EntryStatus,
    /// Classified position from 1, once LFS confirms the result.
    pub finish_position: Option<i16>,
    /// LFS's `RaceConfirmFlags` bits, once finished.
    pub confirm_flags: Option<i32>,
    pub race_time_ms: Option<i64>,
    /// Their fastest completed lap: a race lap as LFS timed it, not
    /// validated like a hotlap.
    pub best_lap_ms: Option<i64>,
    /// Which lap it was, from 1.
    pub best_lap_number: Option<i16>,
    pub laps_done: i32,
    pub pit_stops: i32,
    /// As awarded by the rules at the time.
    pub points: i32,
    /// Safety rating change for this race in hundredths (e.g. `+18` = `+0.18`).
    pub safety_delta: i16,
    /// Clamped safety rating after this race in hundredths (`0..=499`).
    pub safety_after: i16,
}

impl ActiveModelBehavior for ActiveModel {}

/// How an entry's race went.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, EnumIter, DeriveActiveEnum, ToSchema)]
#[serde(rename_all = "snake_case")]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub enum EntryStatus {
    #[sea_orm(string_value = "finished")]
    Finished,
    /// Retired, or still out there when the session ended.
    #[sea_orm(string_value = "dnf")]
    Dnf,
}
