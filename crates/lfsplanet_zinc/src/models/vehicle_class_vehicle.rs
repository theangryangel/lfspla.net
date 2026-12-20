//! Membership of a [`super::vehicle::Model`] in a [`super::vehicle_class::Model`].

use sea_orm::entity::prelude::*;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "zinc_vehicle_class_vehicle")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub class_name: String,
    #[sea_orm(primary_key, auto_increment = false)]
    pub zinc_vehicle_id: i64,
}

impl ActiveModelBehavior for ActiveModel {}
