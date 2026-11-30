//! Catalogue documents for ZINC's licence ladder (`ZincVehicles`), circuits
//! (`ZincTrack`), and race combos (`ZincCombo`).
//!
//! Applied inside `lfsplanet seed`'s single catalogue transaction after shared
//! `Location`, `Track` and `Vehicle` definitions.

mod apply;
mod definition;

use lfsplanet_core::catalogue::SourceDefinition;

pub use apply::apply;
pub use definition::{
    ZincComboDefinition, ZincTrackDefinition, ZincVehicleClassEntry, ZincVehicleEntry,
    ZincVehiclesDefinition, validate,
};

/// A parsed `ZincVehicles` document and the file it came from.
pub type SourceVehicles = SourceDefinition<ZincVehiclesDefinition>;

/// A parsed `ZincTrack` document and the file it came from.
pub type SourceTrack = SourceDefinition<ZincTrackDefinition>;

/// A parsed `ZincCombo` document and the file it came from.
pub type SourceCombo = SourceDefinition<ZincComboDefinition>;

/// What a ZINC catalogue batch changed (or would change, in a dry run).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Applied {
    pub vehicles_changed: bool,
    pub tracks: Vec<String>,
    pub combos: Vec<String>,
}

impl Applied {
    pub fn is_empty(&self) -> bool {
        !self.vehicles_changed && self.tracks.is_empty() && self.combos.is_empty()
    }
}

#[cfg(test)]
mod tests;
