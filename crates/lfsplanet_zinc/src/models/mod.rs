//! ZINC's results and tracking tables.

// `sea_orm::model` generates async trait methods that never await.
#![allow(clippy::unused_async_trait_impl)]

pub mod entry;
pub mod incident;
pub mod round;
