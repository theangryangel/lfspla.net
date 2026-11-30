//! A vehicle on ZINC's licence ladder: a base LFS vehicle with its own ZINC
//! id, optional display name, handicap restrictions, and the points needed to
//! unlock it.

use insim_extra::kitcar::director::Handicap;
use lfsplanet_core::vehicle_id::VehicleId;
use sea_orm::entity::prelude::*;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "zinc_vehicle")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: String,
    pub vehicle_id: VehicleId,
    pub name: Option<String>,
    pub class: Option<String>,
    pub points_required: i32,
    pub h_mass: i16,
    pub h_tres: i16,
    pub tyres: crate::tyres::TyreChoices,
    pub min_safety_rating: Option<i16>,
}

impl ActiveModelBehavior for ActiveModel {}

impl Model {
    /// Performance handicap for this ZINC vehicle variant.
    pub fn handicap(&self) -> Handicap {
        Handicap::new(
            u8::try_from(self.h_mass.clamp(0, i16::from(Handicap::MAX_MASS))).unwrap_or(0),
            u8::try_from(
                self.h_tres
                    .clamp(0, i16::from(Handicap::MAX_INTAKE_RESTRICTION)),
            )
            .unwrap_or(0),
        )
    }
}
