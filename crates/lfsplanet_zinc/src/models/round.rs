//! One race, written once it had results.

use lfsplanet_core::track_id::TrackId;
use sea_orm::entity::prelude::*;

use crate::safety::SafetyMode;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "zinc_round")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    pub upvotes: i32,
    pub downvotes: i32,
    /// The `zinc_combo` this race ran under, if any.
    pub combo_id: Option<String>,
    pub track_id: TrackId,
    /// The layout loaded when the race started, if any.
    pub layout: Option<String>,
    pub race_length_kind: String,
    pub race_length: Option<i32>,
    /// Safety rating policy applied to this race.
    pub safety_mode: SafetyMode,
    /// LFS replay key logged in `Saved MP replay - <key>`, if observed.
    pub replay_key: Option<String>,
    /// Mirrored `.mpr` replay attachment, if fetched and stored.
    pub replay_attachment_id: Option<i64>,
    pub started_at: TimeDateTimeWithTimeZone,
    pub ended_at: TimeDateTimeWithTimeZone,
}

impl ActiveModelBehavior for ActiveModel {}
