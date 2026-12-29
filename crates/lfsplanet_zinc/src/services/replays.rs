//! Mirrors published ZINC `.mpr` race replays from the LFS host into
//! attachment storage via the background job queue.

use std::{sync::Arc, time::Duration};

use anyhow::Context;
use futures::StreamExt;
use lfsplanet_core::models::attachment;
use lfsplanet_jobs::{EnqueueOptions, EnqueueOutcome, Identity, Job, Outcome, Processor};
use object_store::ObjectStore;
use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement, TransactionTrait};
use serde::{Deserialize, Serialize};
use time::{OffsetDateTime, format_description::BorrowedFormatItem, macros::format_description};

const MAX_REPLAY_BYTES: usize = 50 * 1024 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const INITIAL_DELAY: time::Duration = time::Duration::seconds(15);
const MAX_ATTEMPTS: i32 = 4;
const MINUTE_OFFSETS: &[i64] = &[0, 1, -1, 2];
const STAMP_FORMAT: &[BorrowedFormatItem<'_>] =
    format_description!("[year][month][day]_[hour][minute]");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirrorZincReplay {
    pub round_id: i64,
    pub key: String,
    #[serde(with = "time::serde::rfc3339")]
    pub observed_at: OffsetDateTime,
}

impl Job for MirrorZincReplay {
    const KIND: &'static str = "zinc.mirror_replay";
}

impl MirrorZincReplay {
    pub async fn enqueue<C: ConnectionTrait>(
        database: &C,
        round_id: i64,
        key: String,
        observed_at: OffsetDateTime,
    ) -> anyhow::Result<EnqueueOutcome> {
        lfsplanet_jobs::enqueue_with_options(
            database,
            Self {
                round_id,
                key,
                observed_at,
            },
            EnqueueOptions {
                run_at: Some(OffsetDateTime::now_utc() + INITIAL_DELAY),
                max_attempts: Some(MAX_ATTEMPTS),
                identity: Some(Identity::Key(round_id.to_string())),
            },
        )
        .await
    }
}

/// Candidate `.mpr` filenames around `observed_at` (in UTC), ordered most likely first.
pub(crate) fn candidate_filenames(key: &str, observed_at: OffsetDateTime) -> Vec<String> {
    let utc = observed_at.to_offset(time::UtcOffset::UTC);
    MINUTE_OFFSETS
        .iter()
        .filter_map(|&offset| {
            let candidate = utc + time::Duration::minutes(offset);
            let stamp = candidate.format(STAMP_FORMAT).ok()?;
            Some(format!("{key}_{stamp}.mpr"))
        })
        .collect()
}

/// Probes the LFS host's static replay URL and mirrors matched `.mpr` files
/// into attachment storage.
pub struct ZincReplayMirroring {
    database: DatabaseConnection,
    object_store: Arc<dyn ObjectStore>,
    base_url: String,
    client: reqwest::Client,
}

impl std::fmt::Debug for ZincReplayMirroring {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ZincReplayMirroring")
            .field("base_url", &self.base_url)
            .finish_non_exhaustive()
    }
}

impl ZincReplayMirroring {
    pub fn new(
        database: DatabaseConnection,
        object_store: Arc<dyn ObjectStore>,
        base_url: &str,
    ) -> anyhow::Result<Self> {
        let trimmed = base_url.trim().trim_end_matches('/');
        anyhow::ensure!(!trimmed.is_empty(), "replay_base_url must not be empty");
        let client = reqwest::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .user_agent("lfspla.net-zinc")
            .build()
            .context("failed to build replay HTTP client")?;
        Ok(Self {
            database,
            object_store,
            base_url: trimmed.to_owned(),
            client,
        })
    }

    async fn probe_and_download(
        &self,
        candidates: &[String],
    ) -> anyhow::Result<Option<(String, Vec<u8>)>> {
        for filename in candidates {
            let url = format!("{}/{filename}", self.base_url);
            let head = match self.client.head(&url).send().await {
                Ok(response) => response,
                Err(error) => {
                    tracing::debug!(%url, %error, "replay HEAD probe failed");
                    continue;
                }
            };
            if !head.status().is_success() {
                continue;
            }
            if let Some(len) = head.content_length() {
                if len == 0 {
                    continue;
                }
                if usize::try_from(len).is_ok_and(|size| size > MAX_REPLAY_BYTES)
                    || usize::try_from(len).is_err()
                {
                    anyhow::bail!("replay {filename} exceeds maximum size ({len} bytes)");
                }
            }
            let response = self
                .client
                .get(&url)
                .send()
                .await
                .with_context(|| format!("failed to download replay {url}"))?;
            if !response.status().is_success() {
                continue;
            }
            let bytes = read_bounded(response, MAX_REPLAY_BYTES).await?;
            if bytes.is_empty() {
                continue;
            }
            return Ok(Some((filename.clone(), bytes)));
        }
        Ok(None)
    }
}

impl Processor for ZincReplayMirroring {
    type Job = MirrorZincReplay;

    async fn process(&self, job: MirrorZincReplay) -> anyhow::Result<Outcome> {
        let needs_replay = self
            .database
            .query_one_raw(Statement::from_sql_and_values(
                DbBackend::Postgres,
                "SELECT 1 FROM zinc_round WHERE id = $1 AND replay_attachment_id IS NULL",
                [job.round_id.into()],
            ))
            .await?
            .is_some();
        if !needs_replay {
            return Ok(Outcome::Done);
        }

        let candidates = candidate_filenames(&job.key, job.observed_at);
        let Some((filename, bytes)) = self.probe_and_download(&candidates).await? else {
            return Ok(Outcome::Retry {
                after: None,
                detail: format!("published race replay `{}` not found", job.key),
            });
        };

        let size = bytes.len();
        let transaction = self.database.begin().await?;
        let stored = attachment::Model::store_with_filename(
            &transaction,
            self.object_store.as_ref(),
            bytes,
            "mpr",
            "application/octet-stream",
            Some(&filename),
            Some(&filename),
        )
        .await?;
        let _ = transaction
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Postgres,
                "UPDATE zinc_round
                 SET replay_attachment_id = $1
                 WHERE id = $2 AND replay_attachment_id IS NULL",
                [stored.id.into(), job.round_id.into()],
            ))
            .await?;
        transaction.commit().await?;
        tracing::info!(
            round = job.round_id,
            %filename,
            attachment_id = stored.id,
            bytes = size,
            "race replay mirrored"
        );
        Ok(Outcome::Done)
    }
}

async fn read_bounded(response: reqwest::Response, max_bytes: usize) -> anyhow::Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.context("failed reading replay response body")?;
        if out.len().saturating_add(chunk.len()) > max_bytes {
            anyhow::bail!("replay body exceeded {max_bytes} bytes");
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::datetime;

    #[test]
    fn generates_minute_window_across_day_boundary() {
        let at = datetime!(2026-12-17 23:59:55 UTC);
        let names = candidate_filenames("FE3_race_3L_1R_0F", at);
        assert_eq!(
            names,
            vec![
                "FE3_race_3L_1R_0F_20261217_2359.mpr",
                "FE3_race_3L_1R_0F_20261218_0000.mpr",
                "FE3_race_3L_1R_0F_20261217_2358.mpr",
                "FE3_race_3L_1R_0F_20261218_0001.mpr",
            ]
        );
    }
}
