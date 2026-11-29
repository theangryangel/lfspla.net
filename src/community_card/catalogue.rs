//! Catalogue documents for homepage cards. Each supplied document replaces one card.

use crate::community_card::{self, CommunityCardContent, CommunityCardTheme};
use anyhow::{Context, ensure};
use lfsplanet_core::catalogue::{SourceDefinition, assets};
use object_store::ObjectStore;
use sea_orm::{ActiveModelTrait, DatabaseTransaction, EntityTrait, IntoActiveModel};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

/// A parsed card and the YAML file against which its image path is resolved.
pub type SourceCard = SourceDefinition<CommunityCardDefinition>;

/// A card as written in a catalogue file, tagged `kind: CommunityCard`.
#[cfg(test)]
#[derive(Deserialize)]
#[serde(tag = "kind")]
pub enum CardDocument {
    CommunityCard(CommunityCardDefinition),
}

/// Load and validate every card before the catalogue changes.
#[cfg(test)]
pub fn load(paths: &[PathBuf]) -> anyhow::Result<Vec<SourceCard>> {
    let cards = paths
        .iter()
        .map(|source| {
            let CardDocument::CommunityCard(definition) =
                lfsplanet_core::catalogue::load::document(source)?;
            Ok(SourceCard {
                source: source.clone(),
                definition,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    validate(&cards)?;
    Ok(cards)
}

/// Validate parsed cards, including their images, and reject duplicates.
pub fn validate(cards: &[SourceCard]) -> anyhow::Result<()> {
    let mut ids = HashSet::new();
    for SourceCard { source, definition } in cards {
        definition.validate(source)?;
        ensure!(
            ids.insert(definition.id.clone()),
            "duplicate community card {} in {}",
            definition.id,
            source.display()
        );
    }
    Ok(())
}

/// Apply cards inside the caller's catalogue write transaction, returning changed ids.
pub async fn apply(
    transaction: &DatabaseTransaction,
    cards: &[SourceCard],
    object_store: Option<&dyn ObjectStore>,
    dry_run: bool,
) -> anyhow::Result<Vec<String>> {
    let mut changed = Vec::new();
    for card in cards {
        if card
            .definition
            .apply(transaction, object_store, dry_run, &card.source)
            .await?
        {
            changed.push(card.definition.id.clone());
        }
    }
    Ok(changed)
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CommunityCardDefinition {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub sequence: i32,
    #[serde(default = "enabled")]
    pub enabled: bool,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub starts_at: Option<time::OffsetDateTime>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub ends_at: Option<time::OffsetDateTime>,
    #[serde(default)]
    pub sponsored: bool,
    #[serde(default)]
    pub theme: CommunityCardTheme,
    #[serde(default)]
    pub image: Option<PathBuf>,
    pub content: CommunityCardContent,
}

fn enabled() -> bool {
    true
}

impl CommunityCardDefinition {
    fn validate(&self, source: &Path) -> anyhow::Result<()> {
        let validate = || -> anyhow::Result<()> {
            ensure!(
                !self.id.is_empty()
                    && self.id.len() <= 80
                    && self
                        .id
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
                "card id must contain 1 to 80 lowercase letters, digits or hyphens"
            );
            lfsplanet_core::validate::bounded_text(&self.title, "card title", 120)?;
            if let (Some(start), Some(end)) = (self.starts_at, self.ends_at) {
                ensure!(start < end, "starts_at must be earlier than ends_at");
            }
            self.content.validate(self.image.is_some())?;
            if let Some(file) = &self.image {
                assets::read(source, file)?;
            }
            Ok(())
        };
        validate().with_context(|| format!("invalid community card in {}", source.display()))
    }

    async fn apply(
        &self,
        transaction: &DatabaseTransaction,
        object_store: Option<&dyn ObjectStore>,
        dry_run: bool,
        source: &Path,
    ) -> anyhow::Result<bool> {
        self.validate(source)?;
        let existing = community_card::Entity::find_by_id(&self.id)
            .one(transaction)
            .await?;
        let mut image_id = None;
        let mut artwork_changed = false;
        if let Some(file) = &self.image {
            let current = existing.as_ref().and_then(|card| card.image_attachment_id);
            match assets::store(
                transaction,
                object_store,
                assets::read(source, file)?,
                current,
                file,
                dry_run,
            )
            .await?
            {
                assets::AssetChange::Unchanged => image_id = current,
                assets::AssetChange::WouldChange => {
                    image_id = current;
                    artwork_changed = true;
                }
                assets::AssetChange::Stored(id) => image_id = Some(id),
            }
        }
        let desired = community_card::Model {
            id: self.id.clone(),
            title: self.title.clone(),
            sequence: self.sequence,
            enabled: self.enabled,
            starts_at: self.starts_at,
            ends_at: self.ends_at,
            sponsored: self.sponsored,
            theme: serde_json::to_value(self.theme)?
                .as_str()
                .unwrap()
                .to_owned(),
            content: serde_json::to_value(&self.content)?,
            image_attachment_id: image_id,
        };
        if existing.as_ref() == Some(&desired) {
            return Ok(artwork_changed);
        }
        // Set every field: omitted optional fields deliberately clear the old value.
        let active = desired.into_active_model().reset_all();
        if existing.is_some() {
            active.update(transaction).await?;
        } else {
            active.insert(transaction).await?;
        }
        Ok(true)
    }
}
