use std::{
    future::Future,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use sea_orm::{DatabaseConnection, SqlxPostgresConnector};
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;

use crate::{
    EnqueueOptions, EnqueueOutcome, Identity, Job, Outcome, Processor, Runner,
    enqueue_with_options, queue_stats,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct EchoJob {
    value: String,
}

impl Job for EchoJob {
    const KIND: &'static str = "test.echo";
}

struct DoneProcessor(Arc<AtomicUsize>);

impl Processor for DoneProcessor {
    type Job = EchoJob;

    fn process(&self, _job: EchoJob) -> impl Future<Output = anyhow::Result<Outcome>> + Send {
        self.0.fetch_add(1, Ordering::SeqCst);
        std::future::ready(Ok(Outcome::Done))
    }
}

struct FlakyProcessor(Arc<AtomicUsize>);

impl Processor for FlakyProcessor {
    type Job = EchoJob;

    fn process(&self, _job: EchoJob) -> impl Future<Output = anyhow::Result<Outcome>> + Send {
        std::future::ready(match self.0.fetch_add(1, Ordering::SeqCst) {
            0 => Ok(Outcome::Snooze {
                after: Duration::from_millis(10),
            }),
            1 => Ok(Outcome::Retry {
                after: Some(Duration::from_millis(10)),
                detail: "temporary error".to_owned(),
            }),
            _ => Ok(Outcome::Retry {
                after: Some(Duration::from_millis(10)),
                detail: "still failing".to_owned(),
            }),
        })
    }
}

#[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
#[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
async fn deduplicates_active_jobs_and_allows_reenqueue_after_done(
    pool: sqlx::PgPool,
) -> anyhow::Result<()> {
    let db = SqlxPostgresConnector::from_sqlx_postgres_pool(pool.clone());
    let job = EchoJob {
        value: "one".to_owned(),
    };
    let options = EnqueueOptions {
        identity: Some(Identity::Exact),
        ..EnqueueOptions::default()
    };

    let EnqueueOutcome::Enqueued(id) =
        enqueue_with_options(&db, job.clone(), options.clone()).await?
    else {
        anyhow::bail!("expected initial enqueue to succeed");
    };
    assert_eq!(
        enqueue_with_options(&db, job.clone(), options.clone()).await?,
        EnqueueOutcome::Deduplicated
    );

    let seen = Arc::new(AtomicUsize::new(0));
    run_until_state(&pool, &db, DoneProcessor(seen.clone()), id, "done").await?;
    assert_eq!(seen.load(Ordering::SeqCst), 1);

    let EnqueueOutcome::Enqueued(second_id) = enqueue_with_options(&db, job, options).await? else {
        anyhow::bail!("expected re-enqueue after done to succeed");
    };
    assert_ne!(id, second_id);
    Ok(())
}

#[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
#[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
async fn snooze_preserves_attempts_and_retry_exhausts_to_failed(
    pool: sqlx::PgPool,
) -> anyhow::Result<()> {
    let db = SqlxPostgresConnector::from_sqlx_postgres_pool(pool.clone());
    let EnqueueOutcome::Enqueued(id) = enqueue_with_options(
        &db,
        EchoJob {
            value: "flaky".to_owned(),
        },
        EnqueueOptions {
            identity: Some(Identity::Key("flaky:1".to_owned())),
            max_attempts: Some(2),
            ..EnqueueOptions::default()
        },
    )
    .await?
    else {
        anyhow::bail!("expected enqueue");
    };

    let calls = Arc::new(AtomicUsize::new(0));
    run_until_state(&pool, &db, FlakyProcessor(calls.clone()), id, "failed").await?;

    assert_eq!(calls.load(Ordering::SeqCst), 3);
    let (attempts, detail): (i32, Option<String>) =
        sqlx::query_as("SELECT attempt_count, error_detail FROM job WHERE id = $1")
            .bind(id)
            .fetch_one(&pool)
            .await?;
    assert_eq!(attempts, 2);
    assert_eq!(detail.as_deref(), Some("still failing"));

    let outcome = enqueue_with_options(
        &db,
        EchoJob {
            value: "retry-fresh".to_owned(),
        },
        EnqueueOptions {
            identity: Some(Identity::Key("flaky:1".to_owned())),
            ..EnqueueOptions::default()
        },
    )
    .await?;
    assert!(matches!(outcome, EnqueueOutcome::Enqueued(_)));
    Ok(())
}

#[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
#[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
async fn rejects_duplicate_job_kind(pool: sqlx::PgPool) -> anyhow::Result<()> {
    let db = SqlxPostgresConnector::from_sqlx_postgres_pool(pool);
    let err = Runner::new(db)
        .register(DoneProcessor(Arc::new(AtomicUsize::new(0))), 1)?
        .register(FlakyProcessor(Arc::new(AtomicUsize::new(0))), 1)
        .err()
        .expect("duplicate job kind must error");
    assert!(err.to_string().contains("job kind already registered"));
    Ok(())
}

#[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
#[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
async fn queue_stats_aggregates_requested_kinds_only(pool: sqlx::PgPool) -> anyhow::Result<()> {
    let db = SqlxPostgresConnector::from_sqlx_postgres_pool(pool.clone());
    let now = time::OffsetDateTime::now_utc();

    // Ready job (older) + ready job (newer) + scheduled job + running + recent done/failed + old done.
    sqlx::query(
        "INSERT INTO job (kind, payload, state, run_at, locked_at, finished_at) VALUES
         ('test.alpha', '{}'::jsonb, 'pending', $1, NULL, NULL),
         ('test.alpha', '{}'::jsonb, 'pending', $2, NULL, NULL),
         ('test.alpha', '{}'::jsonb, 'pending', $3, NULL, NULL),
         ('test.alpha', '{}'::jsonb, 'running', $2, $2, NULL),
         ('test.alpha', '{}'::jsonb, 'done',    $2, NULL, $2),
         ('test.alpha', '{}'::jsonb, 'failed',  $2, NULL, $2),
         ('test.alpha', '{}'::jsonb, 'done',    $4, NULL, $4),
         ('test.secret', '{}'::jsonb, 'pending', $1, NULL, NULL)",
    )
    .bind(now - time::Duration::minutes(5))
    .bind(now - time::Duration::seconds(10))
    .bind(now + time::Duration::minutes(5))
    .bind(now - time::Duration::hours(2))
    .execute(&pool)
    .await?;

    let stats = queue_stats(&db, &["test.idle", "test.alpha"], Duration::from_secs(3600)).await?;
    assert_eq!(stats.len(), 2);

    assert_eq!(stats[0].kind, "test.idle");
    assert_eq!(stats[0].ready, 0);
    assert_eq!(stats[0].scheduled, 0);
    assert_eq!(stats[0].running, 0);
    assert_eq!(stats[0].oldest_ready_at, None);
    assert_eq!(stats[0].completed_recent, 0);
    assert_eq!(stats[0].failed_recent, 0);

    assert_eq!(stats[1].kind, "test.alpha");
    assert_eq!(stats[1].ready, 2);
    assert_eq!(stats[1].scheduled, 1);
    assert_eq!(stats[1].running, 1);
    assert!(stats[1].oldest_ready_at.is_some());
    assert_eq!(stats[1].completed_recent, 1);
    assert_eq!(stats[1].failed_recent, 1);
    Ok(())
}

async fn run_until_state<P: Processor>(
    pool: &sqlx::PgPool,
    db: &DatabaseConnection,
    processor: P,
    job_id: i64,
    expected_state: &str,
) -> anyhow::Result<()> {
    let (stop, stopped) = oneshot::channel();
    let runner = Runner::new(db.clone())
        .poll_interval(Duration::from_millis(15))?
        .lease_timeout(Duration::from_secs(30))?
        .register(processor, 1)?;
    let task = tokio::spawn(runner.run(async {
        let _ = stopped.await;
    }));

    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let state: String = sqlx::query_scalar("SELECT state FROM job WHERE id = $1")
                .bind(job_id)
                .fetch_one(pool)
                .await?;
            if state == expected_state {
                break anyhow::Ok(());
            }
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    })
    .await??;

    let _ = stop.send(());
    task.await??;
    Ok(())
}
