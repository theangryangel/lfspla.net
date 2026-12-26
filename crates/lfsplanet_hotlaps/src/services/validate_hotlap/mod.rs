//! Validate pending hotlaps while holding their row lock.

use crate::{
    models::{
        Hotlap,
        era::Entity as EraEntity,
        hotlap::{
            ActiveModel as HotlapMutation, Column as HotlapColumn, Entity as HotlapEntity,
            HotlapFilter, HotlapState,
        },
    },
    services::manage_lfs::resolve_installation,
    settings::ValidationSettings,
};
use anyhow::Context;
use lfsplanet_jobs::{RecordProcessor, Step};
use lfsplanet_lfs_installations::HlvcResult;
use object_store::{ObjectStore, ObjectStoreExt, path::Path};
use sea_orm::{
    ActiveModelTrait,
    ActiveValue::Set,
    ColumnTrait, Condition, DatabaseConnection, DatabaseTransaction, EntityTrait, ModelTrait,
    QueryFilter, QueryOrder, QuerySelect, TransactionTrait,
    sea_query::{LockBehavior, LockType},
};
use std::{sync::Arc, time::Duration};
const MAX_ATTEMPTS: i32 = 5;
const RETRY_DELAY: time::Duration = time::Duration::seconds(30);

pub struct HotlapValidation {
    pub database: DatabaseConnection,
    pub object_store: Arc<dyn ObjectStore>,
    pub runtime: lfsplanet_lfs_installations::RuntimeConfig,
    pub installation_root: std::path::PathBuf,
    pub settings: ValidationSettings,
}

impl RecordProcessor for HotlapValidation {
    async fn process_next(&self) -> anyhow::Result<Step> {
        let transaction = self.database.begin().await?;
        // Preserve the application's lock order: catalogue, hotlap, chart.
        // This shared lock allows other admissions/validators but delays bulk repairs.
        lfsplanet_core::db::lock_catalogue_read(&transaction).await?;
        let now = time::OffsetDateTime::now_utc();
        let Some(hotlap) = HotlapEntity::find()
            .uploads()
            .in_state(HotlapState::Pending)
            .filter(HotlapColumn::AttemptCount.lt(MAX_ATTEMPTS))
            .filter(
                Condition::any()
                    .add(HotlapColumn::NextAttemptAt.is_null())
                    .add(HotlapColumn::NextAttemptAt.lte(now)),
            )
            .order_by_asc(HotlapColumn::CreatedAt)
            .order_by_asc(HotlapColumn::Id)
            .lock_with_behavior(LockType::Update, LockBehavior::SkipLocked)
            .one(&transaction)
            .await?
        else {
            transaction.rollback().await?;
            return Ok(Step::Idle);
        };

        let hotlap_id = hotlap.id;
        let era_id = hotlap.era_id;
        let attempt = hotlap.attempt_count + 1;
        tracing::info!(hotlap_id, attempt, "validating hotlap");
        // Bound replay download as LFS execution. Convert timeout into
        // a committed retry outcome, rather than cancelling the transaction.
        let deadline = self
            .settings
            .timeout
            .duration()
            .checked_add(Duration::from_secs(30))
            .context("HLVC deadline is too large")?;
        let checked =
            match tokio::time::timeout(deadline, self.validate(&transaction, &hotlap)).await {
                Ok(result) => result,
                Err(error) => Err(anyhow::Error::new(error).context("hotlap validation timed out")),
            };
        let mut active: HotlapMutation = hotlap.clone().into();
        active.attempt_count = Set(attempt);
        active.started_at = Set(Some(now));
        active.next_attempt_at = Set(None);
        active.finished_at = Set(None);
        active.hlvc_result_code = Set(None);
        active.error_detail = Set(None);
        active.raf_attachment_id = Set(None);
        let published = match checked {
            Ok((result, raf)) => {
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
                if published {
                    if let Some(raf) = raf {
                        match self.store_raf(&transaction, &hotlap, raf).await {
                            Ok(attachment) => active.raf_attachment_id = Set(Some(attachment.id)),
                            Err(error) => {
                                tracing::warn!(?error, hotlap_id, "failed to store RAF attachment")
                            }
                        }
                    } else {
                        tracing::warn!(hotlap_id, "validation produced no usable RAF output");
                    }
                }
                active.state = Set(if published {
                    HotlapState::Valid
                } else {
                    HotlapState::Invalid
                });
                active.hlvc_result_code = Set(Some(i16::from(result.code())));
                active.finished_at = Set(Some(time::OffsetDateTime::now_utc()));
                if !published {
                    active.error_detail = Set(Some(if result == HlvcResult::Ok {
                        "The track and vehicle combination is not eligible for this era".to_owned()
                    } else {
                        result.description().to_owned()
                    }));
                }
                published
            }
            Err(error) => {
                let exhausted = attempt >= MAX_ATTEMPTS;
                active.error_detail = Set(Some(format!("{error:#}")));
                if !exhausted {
                    active.next_attempt_at =
                        Set(Some(time::OffsetDateTime::now_utc() + RETRY_DELAY));
                }
                tracing::error!(
                    hotlap_id,
                    attempt,
                    exhausted,
                    ?error,
                    "hotlap validation failed"
                );
                // Keep failed attempts pending, even when exhausted.
                false
            }
        };
        active.update(&transaction).await?;
        if published {
            let world_record = hotlap.consider_personal_best(&transaction).await?;
            crate::models::WebhookNotification::enqueue_hotlap(&transaction, &hotlap, world_record)
                .await?;
        }
        transaction.commit().await?;
        if published {
            crate::models::badge::rebuild_published_badges(&self.database, era_id).await;
        }
        Ok(Step::Processed)
    }
}

impl HotlapValidation {
    async fn store_raf(
        &self,
        transaction: &DatabaseTransaction,
        hotlap: &Hotlap,
        raf: lfsplanet_lfs_installations::RafFile,
    ) -> anyhow::Result<lfsplanet_core::models::attachment::Model> {
        let player = hotlap
            .find_related(lfsplanet_core::models::player::Entity)
            .one(transaction)
            .await?
            .context("hotlap player missing")?;
        let filename = lfsplanet_spr::ConventionalFilename {
            username: player.lfs_username,
            track: hotlap.track.0,
            vehicle: hotlap.vehicle.0,
            lap_time: Duration::try_from(hotlap.lap_time_ms)?,
            extension: "raf".to_owned(),
        }
        .to_string();
        // A savepoint keeps a telemetry database error from aborting the verdict transaction.
        let savepoint = transaction.begin().await?;
        let result = tokio::time::timeout(
            Duration::from_secs(30),
            lfsplanet_core::models::attachment::Model::store_with_filename(
                &savepoint,
                &*self.object_store,
                raf.bytes,
                "raf",
                "application/octet-stream",
                Some(&raf.filename),
                Some(&filename),
            ),
        )
        .await;
        match result {
            Ok(Ok(attachment)) => {
                savepoint.commit().await?;
                Ok(attachment)
            }
            Ok(Err(error)) => {
                savepoint.rollback().await?;
                Err(error)
            }
            Err(error) => {
                savepoint.rollback().await?;
                Err(error.into())
            }
        }
    }

    async fn validate(
        &self,
        transaction: &DatabaseTransaction,
        hotlap: &Hotlap,
    ) -> anyhow::Result<(HlvcResult, Option<lfsplanet_lfs_installations::RafFile>)> {
        lfsplanet_lfs_installations::ensure_supported()?;
        let id = hotlap
            .spr_attachment_id
            .context("uploaded hotlap has no replay attachment")?;
        let attachment =
            lfsplanet_core::models::attachment::Model::required(transaction, id).await?;
        let key = attachment.object_key;
        let replay = self
            .object_store
            .get(&Path::from(key.as_str()))
            .await?
            .bytes()
            .await
            .with_context(|| format!("failed to download replay {key}"))?;
        let era = EraEntity::find_by_id(hotlap.era_id)
            .one(transaction)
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
        Ok((result.lfs, diagnostic.raf))
    }
}

#[cfg(test)]
mod tests;
