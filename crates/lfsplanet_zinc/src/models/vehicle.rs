//! A ZINC vehicle variant: a base LFS vehicle with its own ZINC id, optional
//! display name, class, handicap restrictions, and tyre choices.

use std::collections::HashMap;

use insim::core::vehicle::Vehicle;
use lfsplanet_core::vehicle_id::VehicleId;
use sea_orm::QuerySelect;
use sea_orm::entity::prelude::*;

/// Maximum added mass handicap in kg supported by LFS (`0..=200`).
pub const MAX_HANDICAP_MASS: u8 = 200;

/// Maximum intake restriction handicap in percent supported by LFS (`0..=50`).
pub const MAX_HANDICAP_INTAKE_RESTRICTION: u8 = 50;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "zinc_vehicle")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    pub vehicle_id: VehicleId,
    pub h_mass: i16,
    pub h_tres: i16,
    pub tyres: crate::tyres::TyreChoices,
    pub active: bool,
}

impl ActiveModelBehavior for ActiveModel {}

/// Load names once with the combo rotation, keeping database reads off packet handlers.
pub async fn catalogue_names(
    database: &DatabaseConnection,
    ids: impl IntoIterator<Item = VehicleId>,
) -> Result<HashMap<VehicleId, String>, DbErr> {
    use lfsplanet_core::models::vehicle as catalogue;
    Ok(catalogue::Entity::find()
        .select_only()
        .column(catalogue::Column::Id)
        .column(catalogue::Column::Name)
        .filter(catalogue::Column::Id.is_in(ids))
        .into_tuple::<(VehicleId, String)>()
        .all(database)
        .await?
        .into_iter()
        .collect())
}

/// Player-facing identity, retaining the LFS code even when a name is known.
pub fn vehicle_label(vehicle: Vehicle, name: Option<&str>) -> String {
    let name = name.or_else(|| {
        lfsplanet_core::models::vehicle::STANDARD_VEHICLES
            .iter()
            .find(|(car, _)| *car == vehicle)
            .map(|(_, name)| *name)
    });
    let code = vehicle.to_string();
    match name.filter(|name| !name.trim().is_empty() && *name != code) {
        Some(name) => format!("{code} - {name}"),
        None => code,
    }
}
