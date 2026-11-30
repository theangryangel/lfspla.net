//! ZINC's results and tracking tables.

// `sea_orm::model` generates async trait methods that never await.
#![allow(clippy::unused_async_trait_impl)]

pub mod combo;
pub mod combo_vehicle;
pub mod entry;
pub mod incident;
pub mod round;
pub mod stats;
pub mod track;
pub mod vehicle;
pub mod vehicle_class;

pub use combo::Model as Combo;
pub use combo_vehicle::Model as ComboVehicle;
pub use entry::{EntryStatus, Model as Entry};
pub use incident::{IncidentKind, Model as Incident};
pub use round::Model as Round;
pub use stats::PlayerZincStats;
pub use track::Model as ZincTrack;
pub use vehicle::Model as ZincVehicle;
pub use vehicle_class::Model as ZincVehicleClass;
