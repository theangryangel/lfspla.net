//! A vehicle on ZINC's licence ladder: a base LFS vehicle with its own ZINC
//! id, optional display name, handicap restrictions, and the points needed to
//! unlock it.

use std::collections::HashMap;

use insim::core::vehicle::Vehicle;
use insim_extra::kitcar::director::Handicap;
use lfsplanet_core::vehicle_id::VehicleId;
use sea_orm::QuerySelect;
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
    /// Keep a curated variant name alongside the full catalogue name.
    pub(crate) fn display_name(&self, catalogue_name: Option<&str>) -> Option<String> {
        match (catalogue_name, self.name.as_deref()) {
            (Some(full), Some(variant)) if full != variant => Some(format!("{full} / {variant}")),
            (Some(name), _) | (None, Some(name)) => Some(name.to_owned()),
            (None, None) => None,
        }
    }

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

/// Load names once with the ladder or rotation, keeping database reads off packet handlers.
pub(crate) async fn catalogue_names(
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
pub(crate) fn vehicle_label(vehicle: Vehicle, name: Option<&str>) -> String {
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
