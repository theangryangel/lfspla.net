//! One [`super::vehicle::Model`] allowed on a [`super::combo::Model`].

use sea_orm::entity::prelude::*;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "zinc_combo_vehicle")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub combo_id: String,
    #[sea_orm(primary_key, auto_increment = false)]
    pub zinc_vehicle_id: i64,
    pub class_name: Option<String>,
}

impl ActiveModelBehavior for ActiveModel {}
