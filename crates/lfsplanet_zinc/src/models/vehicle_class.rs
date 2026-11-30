//! A vehicle class on ZINC's licence ladder (e.g. `Starter`, `TB3`, `TBO`, `GT2`).

use sea_orm::entity::prelude::*;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "zinc_vehicle_class")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub name: String,
    pub description: Option<String>,
    pub sort_order: i16,
}

impl ActiveModelBehavior for ActiveModel {}
