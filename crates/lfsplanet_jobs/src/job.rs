use std::time::Duration;

use anyhow::{Context, ensure};
use sea_orm::{ConnectionTrait, DbBackend, Statement};
use serde::{Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use time::OffsetDateTime;

pub const DEFAULT_MAX_ATTEMPTS: i32 = 1;

pub trait Job: Serialize + DeserializeOwned + Send + Sync + 'static {
    /// Persisted in `job.kind` to route rows to a [`crate::Processor`]. Must stay stable across refactors.
    const KIND: &'static str;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Done,
    /// Reschedules without consuming an attempt (e.g. rate-limit cooldown).
    Snooze {
        after: Duration,
    },
    Retry {
        after: Option<Duration>,
        detail: String,
    },
    Fail {
        detail: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnqueueOutcome {
    Enqueued(i64),
    Deduplicated,
}

/// Deduplication strategy scoped to `(J::KIND, identity_key)` among `pending`
/// jobs. Running, done, and failed jobs are ignored so dirty-flag jobs can be
/// re-enqueued while an earlier run is in flight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Identity {
    Key(String),
    /// SHA-256 of `(J::KIND, serialized payload)`.
    Exact,
}

fn identity_exact(kind: &str, payload: &serde_json::Value) -> anyhow::Result<String> {
    let bytes = serde_json::to_vec(payload).context("failed to serialize job for identity hash")?;
    let mut hasher = Sha256::new();
    hasher.update(kind.as_bytes());
    hasher.update(b":");
    hasher.update(&bytes);
    Ok(hex::encode(hasher.finalize()))
}

#[derive(Debug, Clone, Default)]
pub struct EnqueueOptions {
    pub run_at: Option<OffsetDateTime>,
    pub max_attempts: Option<i32>,
    pub identity: Option<Identity>,
}

pub async fn enqueue<C: ConnectionTrait, J: Job>(
    database: &C,
    job: J,
) -> anyhow::Result<EnqueueOutcome> {
    enqueue_with_options(database, job, EnqueueOptions::default()).await
}

pub async fn enqueue_with_options<C: ConnectionTrait, J: Job>(
    database: &C,
    job: J,
    options: EnqueueOptions,
) -> anyhow::Result<EnqueueOutcome> {
    ensure!(!J::KIND.is_empty(), "job kind must not be empty");
    let max_attempts = options.max_attempts.unwrap_or(DEFAULT_MAX_ATTEMPTS);
    ensure!(max_attempts > 0, "max_attempts must be positive");
    let payload = serde_json::to_value(&job).context("failed to serialize job payload")?;
    let identity_key = match options.identity {
        None => None,
        Some(Identity::Key(key)) => Some(key),
        Some(Identity::Exact) => Some(identity_exact(J::KIND, &payload)?),
    };
    let run_at = options.run_at.unwrap_or_else(OffsetDateTime::now_utc);
    let row = database
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "INSERT INTO job (kind, identity_key, payload, max_attempts, run_at)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (kind, identity_key)
                 WHERE identity_key IS NOT NULL AND state = 'pending'
                 DO NOTHING
             RETURNING id",
            [
                J::KIND.into(),
                identity_key.into(),
                payload.into(),
                max_attempts.into(),
                run_at.into(),
            ],
        ))
        .await
        .with_context(|| format!("failed to enqueue job `{}`", J::KIND))?;
    match row {
        Some(row) => {
            let id: i64 = row.try_get("", "id")?;
            Ok(EnqueueOutcome::Enqueued(id))
        }
        None => Ok(EnqueueOutcome::Deduplicated),
    }
}

pub(crate) struct ClaimedJob {
    pub id: i64,
    pub payload: serde_json::Value,
    pub attempt_count: i32,
    pub max_attempts: i32,
    pub locked_at: OffsetDateTime,
}

pub(crate) async fn claim_next<C: ConnectionTrait>(
    database: &C,
    kind: &'static str,
    lease_timeout: Duration,
) -> anyhow::Result<Option<ClaimedJob>> {
    let lease_secs = lease_timeout.as_secs_f64();
    let row = database
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "UPDATE job
             SET state = 'running',
                 locked_at = now(),
                 attempt_count = attempt_count + 1
             WHERE id = (
                 SELECT id
                 FROM job
                 WHERE kind = $1
                   AND (
                       (state = 'pending' AND run_at <= now())
                       OR (state = 'running' AND locked_at <= now() - make_interval(secs => $2))
                   )
                 ORDER BY run_at ASC, id ASC
                 FOR UPDATE SKIP LOCKED
                 LIMIT 1
             )
             RETURNING id, payload, attempt_count, max_attempts, locked_at",
            [kind.into(), lease_secs.into()],
        ))
        .await
        .with_context(|| format!("failed to claim next job `{kind}`"))?;
    let Some(row) = row else {
        return Ok(None);
    };
    Ok(Some(ClaimedJob {
        id: row.try_get("", "id")?,
        payload: row.try_get("", "payload")?,
        attempt_count: row.try_get("", "attempt_count")?,
        max_attempts: row.try_get("", "max_attempts")?,
        locked_at: row.try_get("", "locked_at")?,
    }))
}

pub(crate) async fn complete<C: ConnectionTrait>(
    database: &C,
    claimed: &ClaimedJob,
    outcome: Outcome,
) -> anyhow::Result<()> {
    let now = OffsetDateTime::now_utc();
    match outcome {
        Outcome::Done => {
            database
                .execute_raw(Statement::from_sql_and_values(
                    DbBackend::Postgres,
                    "UPDATE job
                     SET state = 'done',
                         locked_at = NULL,
                         finished_at = $3,
                         error_detail = NULL
                     WHERE id = $1 AND state = 'running' AND locked_at = $2",
                    [claimed.id.into(), claimed.locked_at.into(), now.into()],
                ))
                .await?;
        }
        Outcome::Snooze { after } => {
            let delay = time::Duration::try_from(after).unwrap_or(time::Duration::seconds(30));
            let run_at = now + delay;
            database
                .execute_raw(Statement::from_sql_and_values(
                    DbBackend::Postgres,
                    "UPDATE job
                     SET state = 'pending',
                         attempt_count = GREATEST(attempt_count - 1, 0),
                         locked_at = NULL,
                         run_at = $3
                     WHERE id = $1 AND state = 'running' AND locked_at = $2",
                    [claimed.id.into(), claimed.locked_at.into(), run_at.into()],
                ))
                .await?;
        }
        Outcome::Retry { after, detail } => {
            if claimed.attempt_count >= claimed.max_attempts {
                mark_failed(database, claimed, detail, now).await?;
            } else {
                let delay = after
                    .and_then(|d| time::Duration::try_from(d).ok())
                    .unwrap_or_else(|| default_backoff(claimed.attempt_count));
                let run_at = now + delay;
                database
                    .execute_raw(Statement::from_sql_and_values(
                        DbBackend::Postgres,
                        "UPDATE job
                         SET state = 'pending',
                             locked_at = NULL,
                             run_at = $3,
                             error_detail = $4
                         WHERE id = $1 AND state = 'running' AND locked_at = $2",
                        [
                            claimed.id.into(),
                            claimed.locked_at.into(),
                            run_at.into(),
                            detail.into(),
                        ],
                    ))
                    .await?;
            }
        }
        Outcome::Fail { detail } => {
            mark_failed(database, claimed, detail, now).await?;
        }
    }
    Ok(())
}

async fn mark_failed<C: ConnectionTrait>(
    database: &C,
    claimed: &ClaimedJob,
    detail: String,
    now: OffsetDateTime,
) -> anyhow::Result<()> {
    database
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "UPDATE job
             SET state = 'failed',
                 locked_at = NULL,
                 finished_at = $3,
                 error_detail = $4
             WHERE id = $1 AND state = 'running' AND locked_at = $2",
            [
                claimed.id.into(),
                claimed.locked_at.into(),
                now.into(),
                detail.into(),
            ],
        ))
        .await?;
    Ok(())
}

/// Exponential backoff: 30s, 60s, 120s, 240s, ... capped at 1 hour.
fn default_backoff(attempt: i32) -> time::Duration {
    let shift = u32::try_from(attempt.saturating_sub(1)).unwrap_or(0).min(7);
    let secs = (30_i64.saturating_mul(1_i64 << shift)).min(3600);
    time::Duration::seconds(secs)
}

pub async fn count_finished<C: ConnectionTrait>(
    database: &C,
    finished_before: OffsetDateTime,
) -> anyhow::Result<u64> {
    let row = database
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT count(*) AS stale
             FROM job
             WHERE state IN ('done', 'failed')
               AND finished_at < $1",
            [finished_before.into()],
        ))
        .await
        .context("failed to count finished jobs")?
        .context("finished job count returned no row")?;
    let count: i64 = row.try_get("", "stale")?;
    Ok(u64::try_from(count.max(0)).unwrap_or(0))
}

pub async fn prune_finished<C: ConnectionTrait>(
    database: &C,
    finished_before: OffsetDateTime,
) -> anyhow::Result<u64> {
    let result = database
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "DELETE FROM job
             WHERE state IN ('done', 'failed')
               AND finished_at < $1",
            [finished_before.into()],
        ))
        .await
        .context("failed to prune finished jobs")?;
    Ok(result.rows_affected())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueKindStats {
    pub kind: String,
    /// Pending jobs whose `run_at <= now`, ready to be claimed by a worker.
    pub ready: u64,
    /// Pending jobs whose `run_at > now` (debounced, snoozed, or waiting on retry backoff).
    pub scheduled: u64,
    /// Jobs currently locked and executing.
    pub running: u64,
    /// Earliest `run_at` among `ready` jobs, if any.
    pub oldest_ready_at: Option<OffsetDateTime>,
    /// Jobs finished with `done` within the requested recent window.
    pub completed_recent: u64,
    /// Jobs finished with `failed` within the requested recent window.
    pub failed_recent: u64,
}

/// Aggregate queue depth and recent throughput for the given `kinds`.
///
/// Only the requested `kinds` are queried and returned, preserving input order
/// and zero-filling kinds that currently have no matching rows. Never reads job
/// payloads, identity keys, or error details.
pub async fn queue_stats<C: ConnectionTrait>(
    database: &C,
    kinds: &[&str],
    recent_window: Duration,
) -> anyhow::Result<Vec<QueueKindStats>> {
    if kinds.is_empty() {
        return Ok(Vec::new());
    }
    let now = OffsetDateTime::now_utc();
    let window = time::Duration::try_from(recent_window).context("recent_window is too large")?;
    let recent_since = now - window;
    let kind_values: Vec<String> = kinds.iter().map(|kind| (*kind).to_owned()).collect();
    let rows = database
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "WITH requested AS (
                 SELECT kind, ord
                 FROM unnest($1::text[]) WITH ORDINALITY AS t(kind, ord)
             ),
             pending AS (
                 SELECT kind,
                        count(*) FILTER (WHERE run_at <= $2) AS ready,
                        count(*) FILTER (WHERE run_at > $2) AS scheduled,
                        min(run_at) FILTER (WHERE run_at <= $2) AS oldest_ready_at
                 FROM job
                 WHERE state = 'pending'
                   AND kind = ANY($1::text[])
                 GROUP BY kind
             ),
             running AS (
                 SELECT kind, count(*) AS running
                 FROM job
                 WHERE state = 'running'
                   AND kind = ANY($1::text[])
                 GROUP BY kind
             ),
             recent AS (
                 SELECT kind,
                        count(*) FILTER (WHERE state = 'done') AS completed_recent,
                        count(*) FILTER (WHERE state = 'failed') AS failed_recent
                 FROM job
                 WHERE state IN ('done', 'failed')
                   AND kind = ANY($1::text[])
                   AND finished_at >= $3
                 GROUP BY kind
             )
             SELECT requested.kind,
                    COALESCE(pending.ready, 0) AS ready,
                    COALESCE(pending.scheduled, 0) AS scheduled,
                    COALESCE(running.running, 0) AS running,
                    pending.oldest_ready_at,
                    COALESCE(recent.completed_recent, 0) AS completed_recent,
                    COALESCE(recent.failed_recent, 0) AS failed_recent
             FROM requested
             LEFT JOIN pending ON pending.kind = requested.kind
             LEFT JOIN running ON running.kind = requested.kind
             LEFT JOIN recent ON recent.kind = requested.kind
             ORDER BY requested.ord",
            [kind_values.into(), now.into(), recent_since.into()],
        ))
        .await
        .context("failed to query job queue stats")?;

    rows.into_iter()
        .map(|row| {
            let ready: i64 = row.try_get("", "ready")?;
            let scheduled: i64 = row.try_get("", "scheduled")?;
            let running: i64 = row.try_get("", "running")?;
            let completed_recent: i64 = row.try_get("", "completed_recent")?;
            let failed_recent: i64 = row.try_get("", "failed_recent")?;
            Ok(QueueKindStats {
                kind: row.try_get("", "kind")?,
                ready: u64::try_from(ready.max(0)).unwrap_or(0),
                scheduled: u64::try_from(scheduled.max(0)).unwrap_or(0),
                running: u64::try_from(running.max(0)).unwrap_or(0),
                oldest_ready_at: row.try_get("", "oldest_ready_at")?,
                completed_recent: u64::try_from(completed_recent.max(0)).unwrap_or(0),
                failed_recent: u64::try_from(failed_recent.max(0)).unwrap_or(0),
            })
        })
        .collect()
}
