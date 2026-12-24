//! A distinct circuit ZINC races on: a base LFS track, optional layout, and
//! optional display name (falling back to the core track's name).

use lfsplanet_core::track_id::TrackId;
use sea_orm::entity::prelude::*;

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
}

impl ActiveModelBehavior for ActiveModel {}
