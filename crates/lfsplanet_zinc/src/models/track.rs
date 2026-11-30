//! A distinct circuit ZINC races on: a base LFS track, optional layout,
//! optional display name (falling back to the core track's name), and the
//! curated times of day that work well on it.

use lfsplanet_core::track_id::TrackId;
use sea_orm::entity::prelude::*;

use crate::safety::SafetyMode;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "zinc_track")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: String,
    pub track_id: TrackId,
    pub name: Option<String>,
    pub layout: Option<String>,
    pub author: Option<String>,
    pub times: Json,
    pub safety_mode: SafetyMode,
}

impl ActiveModelBehavior for ActiveModel {}
