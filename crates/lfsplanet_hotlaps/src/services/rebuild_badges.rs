//! Rebuild era badges via the generic job queue.

use crate::models::era::Entity as EraEntity;
use lfsplanet_jobs::{EnqueueOptions, EnqueueOutcome, Identity, Job, Outcome, Processor};
use sea_orm::{ConnectionTrait, DatabaseConnection, EntityTrait};
use serde::{Deserialize, Serialize};
use time::{Duration, OffsetDateTime};

const MAX_ATTEMPTS: i32 = 5;
// Coalesce bursts of hotlap validations and deletions into a single rebuild.
const DEBOUNCE: Duration = Duration::seconds(10);

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct RebuildEraBadges {
    pub era_id: i64,
}

impl Job for RebuildEraBadges {
    const KIND: &'static str = "hotlap.rebuild_badges";
}

impl RebuildEraBadges {
    pub async fn enqueue<C: ConnectionTrait>(
        database: &C,
        era_id: i64,
    ) -> anyhow::Result<EnqueueOutcome> {
        lfsplanet_jobs::enqueue_with_options(
            database,
            Self { era_id },
            EnqueueOptions {
                run_at: Some(OffsetDateTime::now_utc() + DEBOUNCE),
                max_attempts: Some(MAX_ATTEMPTS),
                identity: Some(Identity::Exact),
            },
        )
        .await
    }
}

pub struct EraBadgeRebuilding {
    pub database: DatabaseConnection,
}

impl Processor for EraBadgeRebuilding {
    type Job = RebuildEraBadges;

    async fn process(&self, job: RebuildEraBadges) -> anyhow::Result<Outcome> {
        let Some(era) = EraEntity::find_by_id(job.era_id)
            .one(&self.database)
            .await?
        else {
            return Ok(Outcome::Done);
        };
        let players = era.rebuild_badges(&self.database).await?;
        tracing::info!(era_id = era.id, players, "player badges rebuilt");
        Ok(Outcome::Done)
    }
}
