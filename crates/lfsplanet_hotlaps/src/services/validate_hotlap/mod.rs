//! Validate pending hotlaps via the generic job queue.

use crate::{
    models::{
        Hotlap,
        era::Entity as EraEntity,
        hotlap::{
            ActiveModel as HotlapMutation, Entity as HotlapEntity, HotlapFilter, HotlapState,
        },
    },
    services::manage_lfs::resolve_installation,
    settings::ValidationSettings,
};
use anyhow::Context;
use lfsplanet_jobs::{EnqueueOptions, EnqueueOutcome, Identity, Job, Outcome, Processor};
use lfsplanet_lfs_installations::HlvcResult;
use object_store::{ObjectStore, ObjectStoreExt, path::Path};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, ConnectionTrait, DatabaseConnection,
    EntityTrait, ModelTrait, QueryFilter, QuerySelect, TransactionTrait,
};
use serde::{Deserialize, Serialize};
use std::{sync::Arc, time::Duration};

const MAX_ATTEMPTS: i32 = 5;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ValidateHotlap {
    pub hotlap_id: i64,
}

impl Job for ValidateHotlap {
    const KIND: &'static str = "hotlap.validate";
}

impl ValidateHotlap {
    pub async fn enqueue<C: ConnectionTrait>(
        database: &C,
        hotlap_id: i64,
    ) -> anyhow::Result<EnqueueOutcome> {
        lfsplanet_jobs::enqueue_with_options(
            database,
            Self { hotlap_id },
            EnqueueOptions {
                max_attempts: Some(MAX_ATTEMPTS),
                identity: Some(Identity::Exact),
                ..Default::default()
            },
        )
        .await
    }
}

pub struct HotlapValidation {
    pub database: DatabaseConnection,
    pub object_store: Arc<dyn ObjectStore>,
    pub runtime: lfsplanet_lfs_installations::RuntimeConfig,
    pub installation_root: std::path::PathBuf,
    pub settings: ValidationSettings,
}

impl Processor for HotlapValidation {
    type Job = ValidateHotlap;

    async fn process(&self, job: ValidateHotlap) -> anyhow::Result<Outcome> {
        let Some(hotlap) = HotlapEntity::find_by_id(job.hotlap_id)
            .uploads()
            .in_state(HotlapState::Pending)
            .one(&self.database)
            .await?
        else {
            return Ok(Outcome::Done);
        };

        let hotlap_id = hotlap.id;
        let era_id = hotlap.era_id;
        tracing::info!(hotlap_id, "validating hotlap");

        let deadline = self
            .settings
            .timeout
            .duration()
            .checked_add(Duration::from_secs(30))
            .context("HLVC deadline is too large")?;
        let result = tokio::time::timeout(deadline, self.validate(&hotlap))
            .await
            .context("hotlap validation timed out")??;

        let transaction = self.database.begin().await?;
        // Preserve the application's lock order: catalogue, hotlap, chart.
        lfsplanet_core::db::lock_catalogue_read(&transaction).await?;
        let Some(hotlap) = HotlapEntity::find_by_id(hotlap_id)
            .uploads()
            .in_state(HotlapState::Pending)
            .lock_exclusive()
            .one(&transaction)
            .await?
        else {
            transaction.rollback().await?;
            return Ok(Outcome::Done);
        };

        // Recheck mutable vehicle availability after external validation.
        let eligible = if result == HlvcResult::Ok {
            hotlap
                .find_related(lfsplanet_core::models::vehicle::Entity)
                .filter(lfsplanet_core::models::vehicle::Column::Available.eq(true))
                .one(&transaction)
                .await?
                .is_some()
        } else {
            false
        };
        let published = result == HlvcResult::Ok && eligible;

        let mut active: HotlapMutation = hotlap.clone().into();
        if published {
            active.state = Set(HotlapState::Valid);
        } else {
            active.state = Set(HotlapState::Invalid);
            active.error_detail = Set(Some(if result == HlvcResult::Ok {
                "The track and vehicle combination is not eligible for this era".to_owned()
            } else {
                result.description().to_owned()
            }));
        }
        active.hlvc_result_code = Set(Some(i16::from(result.code())));
        active.finished_at = Set(Some(time::OffsetDateTime::now_utc()));
        active.update(&transaction).await?;

        if published {
            hotlap.consider_personal_best(&transaction).await?;
        }
        transaction.commit().await?;
        if published {
            crate::models::badge::rebuild_published_badges(&self.database, era_id).await;
        }
        Ok(Outcome::Done)
    }
}

impl HotlapValidation {
    async fn validate(&self, hotlap: &Hotlap) -> anyhow::Result<HlvcResult> {
        lfsplanet_lfs_installations::ensure_supported()?;
        let id = hotlap
            .spr_attachment_id
            .context("uploaded hotlap has no replay attachment")?;
        let attachment =
            lfsplanet_core::models::attachment::Model::required(&self.database, id).await?;
        let key = attachment.object_key;
        let replay = self
            .object_store
            .get(&Path::from(key.as_str()))
            .await?
            .bytes()
            .await
            .with_context(|| format!("failed to download replay {key}"))?;
        let era = EraEntity::find_by_id(hotlap.era_id)
            .one(&self.database)
            .await?
            .context("hotlap references a missing era")?;
        let installation = resolve_installation(&self.installation_root, &era.installation_id)?;
        let diagnostic = lfsplanet_lfs_installations::validate(
            &self.runtime,
            &installation,
            &replay,
            self.settings.timeout.duration(),
        )
        .await?;
        if !diagnostic.output.stderr.is_empty() {
            tracing::debug!(stderr = %String::from_utf8_lossy(&diagnostic.output.stderr), "validation diagnostics");
        }
        let result = diagnostic.result()?;
        tracing::debug!(
            child_pid = result.child_pid,
            process_exit_code = result.process_exit_code,
            runtime_exit_code = result.runtime_exit_code,
            lfs_exit_code = result.lfs.code(),
            "validation completed"
        );
        Ok(result.lfs)
    }
}

#[cfg(test)]
mod tests;
