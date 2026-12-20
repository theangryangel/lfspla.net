//! Catalogue documents for ZINC's vehicle classes (`ZincClasses`) and circuits
//! (`ZincTrack`, including inline `combos`).
//!
//! Applied inside `lfsplanet seed`'s single catalogue transaction after shared
//! `Location`, `Track` and `Vehicle` definitions.

mod apply;
mod definition;

use lfsplanet_core::catalogue::SourceDefinition;

pub use apply::apply;
pub use definition::{
    ComboVehicleRef, ZincClassesDefinition, ZincComboDefinition, ZincTrackDefinition,
    ZincVehicleClassEntry, ZincVehicleEntry, validate,
};

/// A parsed `ZincClasses` document and the file it came from.
pub type SourceClasses = SourceDefinition<ZincClassesDefinition>;

/// A parsed `ZincTrack` document and the file it came from.
pub type SourceTrack = SourceDefinition<ZincTrackDefinition>;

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
