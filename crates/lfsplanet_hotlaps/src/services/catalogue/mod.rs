//! The `Era` catalogue kind. Shared kinds live in [`lfsplanet_core::catalogue`].

mod apply;
pub mod eras;
pub mod load;

pub use apply::{PendingEras, seed, seed_in};

use crate::models::era::definition::EraDefinition;
use serde::{Deserialize, Serialize};

/// A loaded era and the file it came from.
pub type EraSource = lfsplanet_core::catalogue::SourceDefinition<EraDefinition>;

/// An era as written in a catalogue file, tagged `kind: Era`.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind")]
pub enum EraDocument {
    Era(EraDefinition),
}

#[cfg(test)]
mod tests;
