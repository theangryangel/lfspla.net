//! Canonical metadata and authored artwork for each supplied track.

use super::assets;
use crate::models::track::{ActiveModel, Column, Entity, TrackClub, TrackClubs, TrackSplits};
use anyhow::{Context, ensure};
use insim_core::track::Track;
use object_store::ObjectStore;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, DatabaseTransaction, EntityTrait, IntoActiveModel, QueryFilter,
    Set, sea_query::Expr,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TrackDefinition {
    pub id: Track,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_drag: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub splits: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clubs: Vec<TrackClub>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<PathBuf>,
}

impl TrackDefinition {
    pub fn validate(&self, source: &Path) -> anyhow::Result<()> {
        for file in self.outline.iter().chain(&self.image) {
            assets::read(source, file)?;
        }
        ensure!(
            self.splits.len() <= 3,
            "track {} in {} defines {} splits, at most 3 are supported",
            self.id,
            source.display(),
            self.splits.len()
        );
        for (index, label) in self.splits.iter().enumerate() {
            ensure!(
                !label.trim().is_empty(),
                "track {} in {} has a blank split label at index {index}",
                self.id,
                source.display()
            );
        }
        let mut seen_club_ids = HashSet::new();
        for (index, club) in self.clubs.iter().enumerate() {
            ensure!(
                !club.id.is_empty()
                    && club.id.bytes().all(|b| b.is_ascii_lowercase()
                        || b.is_ascii_digit()
                        || matches!(b, b'-' | b'_')),
                "track {} in {} has invalid club id {:?}; use lowercase letters, digits, '-' or '_'",
                self.id,
                source.display(),
                club.id
            );
            ensure!(
                seen_club_ids.insert(club.id.as_str()),
                "track {} in {} defines duplicate club id {:?}",
                self.id,
                source.display(),
                club.id
            );
            ensure!(
                !club.label.trim().is_empty(),
                "track {} in {} has a blank label for club {:?}",
                self.id,
                source.display(),
                club.id
            );
            ensure!(
                club.min_time_ms.is_some() || club.max_time_ms.is_some(),
                "track {} in {} club {:?} must set min_time_ms and/or max_time_ms",
                self.id,
                source.display(),
                club.id
            );
            if let Some(min) = club.min_time_ms {
                ensure!(
                    min >= 0,
                    "track {} in {} club {:?} has negative min_time_ms",
                    self.id,
                    source.display(),
                    club.id
                );
            }
            if let Some(max) = club.max_time_ms {
                ensure!(
                    max >= 1,
                    "track {} in {} club {:?} must have positive max_time_ms",
                    self.id,
                    source.display(),
                    club.id
                );
            }
            if let (Some(min), Some(max)) = (club.min_time_ms, club.max_time_ms) {
                ensure!(
                    min < max,
                    "track {} in {} club {:?} has min_time_ms ({min}) >= max_time_ms ({max})",
                    self.id,
                    source.display(),
                    club.id
                );
            }
            if index > 0 {
                let previous = &self.clubs[index - 1];
                let Some(prev_max) = previous.max_time_ms else {
                    anyhow::bail!(
                        "track {} in {} club {:?} cannot precede another club without max_time_ms",
                        self.id,
                        source.display(),
                        previous.id
                    );
                };
                let Some(min) = club.min_time_ms else {
                    anyhow::bail!(
                        "track {} in {} club {:?} cannot follow another club without min_time_ms",
                        self.id,
                        source.display(),
                        club.id
                    );
                };
                ensure!(
                    prev_max <= min,
                    "track {} in {} clubs {:?} and {:?} overlap or are out of order",
                    self.id,
                    source.display(),
                    previous.id,
                    club.id
                );
            }
        }
        Ok(())
    }

    pub async fn apply(
        &self,
        transaction: &DatabaseTransaction,
        object_store: Option<&dyn ObjectStore>,
        dry_run: bool,
        source: &Path,
        location: &str,
    ) -> anyhow::Result<bool> {
        let id = self.id.to_string();
        let track = Entity::find_by_id(crate::track_id::TrackId(self.id))
            .one(transaction)
            .await?;
        let name = self.id.complete_name().to_owned();
        let license = self.id.license().to_string().to_ascii_lowercase();
        let sequence = i32::try_from(
            Track::ALL
                .iter()
                .position(|track| *track == self.id)
                .context("track is missing from the canonical catalogue")?,
        )?;
        let mut changed = track.as_ref().is_none_or(|track| {
            track.name != name
                || track.license != license
                || track.location != location
                || track.reverse != self.id.is_reverse()
                || track.open_configuration != self.id.is_open()
                || track.is_drag != self.is_drag
                || track.splits.0 != self.splits
                || track.clubs.0 != self.clubs
                || track.sequence != sequence
        });
        if changed {
            let mut model = track
                .clone()
                .map(IntoActiveModel::into_active_model)
                .unwrap_or(ActiveModel {
                    id: Set(self.id.into()),
                    outline_attachment_id: Set(None),
                    image_attachment_id: Set(None),
                    ..Default::default()
                });
            model.name = Set(name);
            model.license = Set(license);
            model.location = Set(location.to_owned());
            model.reverse = Set(self.id.is_reverse());
            model.open_configuration = Set(self.id.is_open());
            model.is_drag = Set(self.is_drag);
            model.splits = Set(TrackSplits(self.splits.clone()));
            model.clubs = Set(TrackClubs(self.clubs.clone()));
            model.sequence = Set(sequence);
            if track.is_some() {
                model.update(transaction).await
            } else {
                model.insert(transaction).await
            }
            .with_context(|| format!("failed to apply track {id} in {}", source.display()))?;
        }
        for (file, current, column) in [
            (
                &self.outline,
                track.as_ref().and_then(|track| track.outline_attachment_id),
                Column::OutlineAttachmentId,
            ),
            (
                &self.image,
                track.as_ref().and_then(|track| track.image_attachment_id),
                Column::ImageAttachmentId,
            ),
        ] {
            let Some(file) = file else { continue };
            let asset = assets::read(source, file)?;
            match assets::store(transaction, object_store, asset, current, file, dry_run).await? {
                assets::AssetChange::Unchanged => {}
                assets::AssetChange::WouldChange => changed = true,
                assets::AssetChange::Stored(attachment_id) => {
                    changed = true;
                    Entity::update_many()
                        .filter(Column::Id.eq(&id))
                        .col_expr(column, Expr::value(attachment_id))
                        .exec(transaction)
                        .await?;
                }
            }
        }
        Ok(changed)
    }
}

#[cfg(test)]
mod tests;
