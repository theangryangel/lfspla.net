//! ZINC's results and tracking tables.

// `sea_orm::model` generates async trait methods that never await.
#![allow(clippy::unused_async_trait_impl)]

pub mod combo;
pub mod combo_vehicle;
pub mod entry;
pub mod event;
pub mod event_result;
pub mod incident;
pub mod round;
pub mod stats;
pub mod track;
pub mod vehicle;
pub mod vehicle_class;

pub use entry::EntryStatus;
pub use incident::IncidentKind;
pub use stats::PlayerZincStats;
