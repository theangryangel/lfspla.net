//! ZINC's results and tracking tables.

// `sea_orm::model` generates async trait methods that never await.
#![allow(clippy::unused_async_trait_impl)]

pub mod combo;
pub mod combo_class;
pub mod combo_vehicle;
pub mod entry;
pub mod event;
pub mod event_incident;
pub mod event_lap;
pub mod event_vehicle;
pub mod incident;
pub mod round;
pub mod stats;
pub mod track;
pub mod vehicle;
pub mod vehicle_class;
pub mod vehicle_class_vehicle;

pub use entry::EntryStatus;
pub use event::EventConfig;
pub use incident::IncidentKind;
pub use stats::PlayerZincStats;
