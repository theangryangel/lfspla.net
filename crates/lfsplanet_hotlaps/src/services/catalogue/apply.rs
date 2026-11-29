//! Apply era batches under the shared catalogue write transaction.

use super::{
    EraSource,
    eras::{self, EraChange},
};
use crate::{
    era_slug::EraSlug,
    models::{
        Era,
        era::{Entity as EraEntity, definition},
    },
};
use anyhow::{Context, ensure};
use lfsplanet_core::db;
use sea_orm::{DatabaseConnection, DatabaseTransaction, EntityTrait, TransactionTrait};
use std::collections::HashSet;
use validator::Validate;

/// Eras applied inside a caller's transaction, with badge rebuilds outstanding.
pub struct PendingEras {
    /// Eras changed, or that would change in a dry run.
    pub applied: Vec<EraSlug>,
    changed_eras: Vec<Era>,
}

impl PendingEras {
    /// Rebuild badges for changed eras. Call after the caller's transaction commits:
    /// rebuilds take the catalogue write lock themselves.
    pub async fn finish(self, database: &DatabaseConnection) -> anyhow::Result<Vec<EraSlug>> {
        for era in self.changed_eras {
            era.rebuild_badges(database).await.with_context(|| {
                format!(
                    "era {} was applied, but badge rebuilding failed; run hotlaps rebadge --all",
                    era.slug
                )
            })?;
        }
        Ok(self.applied)
    }
}

/// Apply eras under one lock, with review before persistence.
/// Dry runs validate proposed rows and roll back without rebuilding projections or badges.
pub async fn seed(
    database: &DatabaseConnection,
    sources: &[EraSource],
    dry_run: bool,
    review: impl FnOnce(&[EraChange]) -> anyhow::Result<()>,
) -> anyhow::Result<Vec<EraSlug>> {
    let transaction = database.begin().await?;
    db::lock_catalogue_write(&transaction).await?;
    let pending = seed_in(&transaction, sources, dry_run, review).await?;
    if dry_run {
        transaction.rollback().await?;
        return Ok(pending.applied);
    }
    transaction.commit().await?;
    pending.finish(database).await
}

/// Apply eras inside the caller's transaction, which must already hold
/// [`db::lock_catalogue_write`] and have applied any shared documents (tracks,
/// vehicles, badges) the eras rely on. Ranking badge references are checked even
/// when `sources` is empty, as shared badge changes can break them. The caller
/// rolls back dry runs, otherwise commits and then calls [`PendingEras::finish`].
pub async fn seed_in(
    transaction: &DatabaseTransaction,
    sources: &[EraSource],
    dry_run: bool,
    review: impl FnOnce(&[EraChange]) -> anyhow::Result<()>,
) -> anyhow::Result<PendingEras> {
    let mut ids = HashSet::new();
    for source in sources {
        let definition = &source.definition;
        definition
            .validate()
            .with_context(|| format!("invalid era definition {}", definition.id))?;
        ensure!(
            ids.insert(&definition.id),
            "duplicate era {} in input",
            definition.id
        );
    }
    let mut changes = Vec::new();
    if !sources.is_empty() {
        let existing_models = EraEntity::find().all(transaction).await?;
        let existing_definitions = definition::list(transaction).await?;
        for source in sources {
            let desired = &source.definition;
            let model = existing_models
                .iter()
                .find(|model| model.slug == desired.id);
            let existing = existing_definitions
                .iter()
                .find(|era| era.id == desired.id)
                .cloned();
            let affected = if let Some(model) = model {
                eras::affected_hotlaps(transaction, model.id, desired).await?
            } else {
                Vec::new()
            };
            changes.push(EraChange {
                existing,
                desired: desired.clone(),
                affected,
            });
        }
    }
    review(&changes)?;
    let mut applied = Vec::new();
    for (source, change) in sources.iter().zip(&changes) {
        if change.existing.as_ref() == Some(&change.desired) {
            continue;
        }
        let definition = &source.definition;
        let existing = Era::find_by_slug(transaction, &definition.id).await?;
        eras::persist(transaction, existing, definition)
            .await
            .with_context(|| {
                format!(
                    "failed to apply catalogue definition {}",
                    source.source.display()
                )
            })?;
        applied.push(definition.id.clone());
    }
    if !sources.is_empty() {
        Era::validate_version_requirements(transaction)
            .await
            .context("the proposed era would make the catalogue invalid")?;
    }
    eras::validate_ranking_references(transaction).await?;
    if dry_run {
        return Ok(PendingEras {
            applied: Vec::new(),
            changed_eras: Vec::new(),
        });
    }
    let mut changed_eras = Vec::new();
    for slug in &applied {
        let era = Era::find_by_slug(transaction, slug)
            .await?
            .expect("persisted era must exist");
        era.rebuild_personal_bests(transaction).await?;
        changed_eras.push(era);
    }
    Ok(PendingEras {
        applied,
        changed_eras,
    })
}
