//! A full [`super::vehicle_class::Model`] allowed on a [`super::combo::Model`].

use sea_orm::entity::prelude::*;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "zinc_combo_class")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub combo_id: String,
    #[sea_orm(primary_key, auto_increment = false)]
    pub class_name: String,
}

impl ActiveModelBehavior for ActiveModel {}
