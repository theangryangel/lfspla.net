//! Load complete batches of shared documents before changing the catalogue.

use super::{CatalogueDefinition, SourceDefinition};
use anyhow::{Context, ensure};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

/// Parse one tagged document, naming the file in any error.
pub fn document<T: serde::de::DeserializeOwned>(source: &Path) -> anyhow::Result<T> {
    let input = std::fs::read_to_string(source)
        .with_context(|| format!("failed to read catalogue file {}", source.display()))?;
    serde_saphyr::from_str::<T>(&input)
        .with_context(|| format!("failed to parse catalogue definition {}", source.display()))
}

/// Load tagged files selected explicitly by the caller (including shell globs).
pub fn files(paths: &[PathBuf]) -> anyhow::Result<Vec<SourceDefinition<CatalogueDefinition>>> {
    ensure!(!paths.is_empty(), "at least one catalogue file is required");
    ensure!(
        paths.iter().all(|path| path != Path::new("-")),
        "stdin is not supported; supply catalogue YAML file paths"
    );
    let documents = paths
        .iter()
        .map(|source| {
            Ok(SourceDefinition {
                source: source.clone(),
                definition: document(source)?,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    validate(&documents)?;
    Ok(documents)
}

/// Validate parsed documents, including their artwork, and reject duplicates.
pub fn validate(documents: &[SourceDefinition<CatalogueDefinition>]) -> anyhow::Result<()> {
    let mut ids = HashSet::new();
    for SourceDefinition { source, definition } in documents {
        match definition {
            CatalogueDefinition::Badge(badge) => {
                badge.validate(source)?;
                ensure!(
                    ids.insert(("Badge", badge.id.to_string())),
                    "duplicate badge {} in {}",
                    badge.id,
                    source.display()
                );
            }
            CatalogueDefinition::CommunityCard(card) => {
                card.validate(source)?;
                ensure!(
                    ids.insert(("CommunityCard", card.id.clone())),
                    "duplicate community card {} in {}",
                    card.id,
                    source.display()
                );
            }
            CatalogueDefinition::Location(location) => {
                location.validate(source)?;
                ensure!(
                    ids.insert(("Location", location.id.clone())),
                    "duplicate location {} in {}",
                    location.id,
                    source.display()
                );
                for track in &location.tracks {
                    ensure!(
                        ids.insert(("Track", track.id.to_string())),
                        "duplicate track {} in {}",
                        track.id,
                        source.display()
                    );
                }
            }
            CatalogueDefinition::Vehicle(vehicle) => {
                vehicle.validate(source)?;
                ensure!(
                    ids.insert(("Vehicle", vehicle.id.to_string())),
                    "duplicate vehicle {} in {}",
                    vehicle.id,
                    source.display()
                );
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
