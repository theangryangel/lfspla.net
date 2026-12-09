//! Something that happened to a player while racing.

use sea_orm::entity::prelude::*;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "zinc_incident")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    pub round_id: i64,
    pub player_id: i64,
    /// The other driver, for a collision with a human.
    pub other_player_id: Option<i64>,
    pub kind: IncidentKind,
    /// The lap in progress, from 1.
    pub lap: Option<i32>,
    pub occurred_at: TimeDateTimeWithTimeZone,
    /// Metres per second, for contact.
    pub closing_speed: Option<f32>,
    /// Anything else worth keeping, such as the penalty given.
    pub detail: Option<Json>,
}

impl ActiveModelBehavior for ActiveModel {}

/// What happened.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub enum IncidentKind {
    /// They caused a yellow flag.
    #[sea_orm(string_value = "yellow_flag")]
    YellowFlag,
    /// They were shown a blue flag.
    #[sea_orm(string_value = "blue_flag")]
    BlueFlag,
    /// They cleanly yielded to a lapping car after being shown a blue flag.
    #[sea_orm(string_value = "blue_flag_yield")]
    BlueFlagYield,
    /// Contact with another car, whoever's fault.
    #[sea_orm(string_value = "collision")]
    Collision,
    /// They hit an object.
    #[sea_orm(string_value = "object_hit")]
    ObjectHit,
    /// LFS gave them a penalty.
    #[sea_orm(string_value = "penalty")]
    Penalty,
    /// They teleported to the pits.
    #[sea_orm(string_value = "teleport_to_pits")]
    TeleportToPits,
}
