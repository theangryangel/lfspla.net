//! Tagged YAML catalogue documents.
//!
//! Every catalogue file names its `kind`. This module owns the shared kinds
//! (`Badge`, `CommunityCard`, `Location` and `Vehicle`) and the pieces each
//! domain crate builds its own kinds from: [`SourceDefinition`],
//! [`load::document`] and [`assets`]. Domain crates own their kinds (hotlaps
//! owns `Era`), and the application composes every kind into one tagged
//! document enum, applying these shared kinds first in one transaction under
//! [`crate::db::lock_catalogue_write`].

pub mod assets;
pub mod badges;
pub mod community_cards;
#[cfg(any(test, feature = "test-support"))]
pub mod fixtures;
pub mod load;
pub mod locations;
pub mod tracks;
pub mod vehicles;

use sea_orm::{DatabaseConnection, DatabaseTransaction, TransactionTrait};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// A parsed document and the YAML file against which its asset paths resolve.
#[derive(Clone, Debug)]
pub struct SourceDefinition<T> {
    pub source: PathBuf,
    pub definition: T,
}

/// The catalogue kinds shared by every domain.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind")]
pub enum CatalogueDefinition {
    Badge(badges::BadgeDefinition),
    CommunityCard(community_cards::CommunityCardDefinition),
    Location(locations::LocationDefinition),
    Vehicle(vehicles::VehicleDefinition),
}

impl CatalogueDefinition {
    pub async fn apply(
        &self,
        transaction: &DatabaseTransaction,
        object_store: Option<&dyn object_store::ObjectStore>,
        dry_run: bool,
        source: &Path,
    ) -> anyhow::Result<Applied> {
        let mut applied = Applied::default();
        match self {
            Self::Badge(definition) => {
                if definition
                    .apply(transaction, object_store, dry_run, source)
                    .await?
                {
                    applied.badges.push(definition.id.to_string());
                }
            }
            Self::CommunityCard(definition) => {
                if definition
                    .apply(transaction, object_store, dry_run, source)
                    .await?
                {
                    applied.community_cards.push(definition.id.clone());
                }
            }
            Self::Vehicle(definition) => {
                if definition
                    .apply(transaction, object_store, dry_run, source)
                    .await?
                {
                    applied.vehicles.push(definition.id.to_string());
                }
            }
            Self::Location(definition) => {
                return definition
                    .apply(transaction, object_store, dry_run, source)
                    .await;
            }
        }
        Ok(applied)
    }
}

/// What a batch of shared documents changed (or would change, in a dry run).
#[derive(Debug, Default)]
pub struct Applied {
    pub badges: Vec<String>,
    pub community_cards: Vec<String>,
    pub locations: Vec<String>,
    pub tracks: Vec<String>,
    pub vehicles: Vec<String>,
}

impl Applied {
    pub fn is_empty(&self) -> bool {
        self.badges.is_empty()
            && self.community_cards.is_empty()
            && self.locations.is_empty()
            && self.tracks.is_empty()
            && self.vehicles.is_empty()
    }

    fn extend(&mut self, other: Self) {
        self.badges.extend(other.badges);
        self.community_cards.extend(other.community_cards);
        self.locations.extend(other.locations);
        self.tracks.extend(other.tracks);
        self.vehicles.extend(other.vehicles);
    }
}

/// Apply shared documents inside the caller's transaction, which must already
/// hold [`crate::db::lock_catalogue_write`].
pub async fn seed_in(
    transaction: &DatabaseTransaction,
    sources: &[SourceDefinition<CatalogueDefinition>],
    object_store: Option<&dyn object_store::ObjectStore>,
    dry_run: bool,
) -> anyhow::Result<Applied> {
    let mut applied = Applied::default();
    for source in sources {
        applied.extend(
            source
                .definition
                .apply(transaction, object_store, dry_run, &source.source)
                .await?,
        );
    }
    Ok(applied)
}

/// Apply shared documents in their own locked transaction. Dry runs roll back.
pub async fn seed(
    database: &DatabaseConnection,
    sources: &[SourceDefinition<CatalogueDefinition>],
    object_store: Option<&dyn object_store::ObjectStore>,
    dry_run: bool,
) -> anyhow::Result<Applied> {
    let transaction = database.begin().await?;
    crate::db::lock_catalogue_write(&transaction).await?;
    let applied = seed_in(&transaction, sources, object_store, dry_run).await?;
    if dry_run {
        transaction.rollback().await?;
    } else {
        transaction.commit().await?;
    }
    Ok(applied)
}
