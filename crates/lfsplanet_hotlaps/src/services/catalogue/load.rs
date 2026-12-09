//! Load complete batches of era documents before changing the catalogue.

use super::{EraDocument, EraSource};
use crate::models::era::definition::normalise_file;
use anyhow::{Context, ensure};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};
use validator::Validate;

/// Load tagged era files selected explicitly by the caller.
pub fn files(paths: &[PathBuf]) -> anyhow::Result<Vec<EraSource>> {
    ensure!(!paths.is_empty(), "at least one catalogue file is required");
    ensure!(
        paths.iter().all(|path| path != Path::new("-")),
        "stdin is not supported; supply catalogue YAML file paths"
    );
    let mut documents = paths
        .iter()
        .map(|source| {
            let EraDocument::Era(era) = lfsplanet_core::catalogue::load::document(source)?;
            Ok(EraSource {
                source: source.clone(),
                definition: era,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    prepare(&mut documents)?;
    Ok(documents)
}

/// Normalise and validate parsed eras, and reject duplicates.
pub fn prepare(documents: &mut [EraSource]) -> anyhow::Result<()> {
    let mut ids = HashSet::new();
    for EraSource { source, definition } in documents {
        normalise_file(definition);
        definition
            .validate()
            .with_context(|| format!("invalid era in {}", source.display()))?;
        ensure!(
            ids.insert(definition.id.to_string()),
            "duplicate era {} in {}",
            definition.id,
            source.display()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests;
