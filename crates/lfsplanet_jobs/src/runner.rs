use std::{
    any::{TypeId, type_name},
    collections::HashSet,
    future::Future,
    sync::Arc,
    time::Duration,
};

use anyhow::{Context, ensure};
use sea_orm::DatabaseConnection;
use tokio::{
    sync::{Semaphore, watch},
    task::JoinSet,
};

use crate::job::{Job, Outcome, claim_next, complete};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Processed,
    Idle,
}

pub trait Processor: Send + Sync + 'static {
    type Job: Job;

    fn process(&self, job: Self::Job) -> impl Future<Output = anyhow::Result<Outcome>> + Send;
}

/// Low-level processor for application-owned tables. Prefer [`Job`] + [`Processor`].
pub trait RecordProcessor: Send + Sync + 'static {
    fn process_next(&self) -> impl Future<Output = anyhow::Result<Step>> + Send;
}

struct JobWorker<P: Processor> {
    database: DatabaseConnection,
    processor: P,
    lease_timeout: Duration,
}

impl<P: Processor> RecordProcessor for JobWorker<P> {
    async fn process_next(&self) -> anyhow::Result<Step> {
        let Some(claimed) = claim_next(&self.database, P::Job::KIND, self.lease_timeout).await?
        else {
            return Ok(Step::Idle);
        };
        if claimed.attempt_count > claimed.max_attempts {
            complete(
                &self.database,
                &claimed,
                Outcome::Fail {
                    detail: "job exceeded max attempts after worker lease expired".to_owned(),
                },
            )
            .await?;
            return Ok(Step::Processed);
        }
        let outcome = match serde_json::from_value::<P::Job>(claimed.payload.clone()) {
            Ok(job) => match self.processor.process(job).await {
                Ok(outcome) => outcome,
                Err(error) => {
                    tracing::error!(
                        job_id = claimed.id,
                        kind = P::Job::KIND,
                        attempt = claimed.attempt_count,
                        ?error,
                        "job processor returned an error"
                    );
                    Outcome::Retry {
                        after: None,
                        detail: format!("{error:#}"),
                    }
                }
            },
            Err(error) => {
                tracing::error!(
                    job_id = claimed.id,
                    kind = P::Job::KIND,
                    ?error,
                    "failed to deserialize job payload"
                );
                Outcome::Fail {
                    detail: format!("invalid job payload: {error}"),
                }
            }
        };
        complete(&self.database, &claimed, outcome).await?;
        Ok(Step::Processed)
    }
}

type Start = Box<
    dyn FnOnce(&mut JoinSet<()>, watch::Receiver<bool>, Option<Arc<Semaphore>>, Duration, Duration)
        + Send,
>;

/// Runs registered job and record processors with graceful shutdown and optional
/// per-process concurrency limits.
pub struct Runner {
    database: Option<DatabaseConnection>,
    max_concurrency: Option<usize>,
    poll_interval: Duration,
    lease_timeout: Duration,
    kinds: HashSet<&'static str>,
    record_processors: HashSet<TypeId>,
    starters: Vec<Start>,
}

impl Default for Runner {
    fn default() -> Self {
        Self {
            database: None,
            max_concurrency: None,
            poll_interval: Duration::from_secs(1),
            lease_timeout: Duration::from_secs(300),
            kinds: HashSet::new(),
            record_processors: HashSet::new(),
            starters: Vec::new(),
        }
    }
}

impl Runner {
    /// Create a runner backed by PostgreSQL for [`Processor`] registrations.
    pub fn new(database: DatabaseConnection) -> Self {
        Self {
            database: Some(database),
            ..Self::default()
        }
    }

    /// Create a runner without a database connection (for [`RecordProcessor`]s or tests).
    pub fn without_database() -> Self {
        Self::default()
    }

    /// Cap the total number of concurrently executing jobs across all registered
    /// processors in this worker process.
    pub fn max_concurrency(mut self, limit: usize) -> anyhow::Result<Self> {
        ensure!(limit > 0, "max_concurrency must be positive");
        self.max_concurrency = Some(limit);
        Ok(self)
    }

    /// Delay after an idle iteration or unexpected error across all workers.
    pub fn poll_interval(mut self, interval: Duration) -> anyhow::Result<Self> {
        ensure!(!interval.is_zero(), "poll interval must be positive");
        self.poll_interval = interval;
        Ok(self)
    }

    /// How long a `running` job may stay locked before another worker reclaims it.
    pub fn lease_timeout(mut self, timeout: Duration) -> anyhow::Result<Self> {
        ensure!(!timeout.is_zero(), "lease timeout must be positive");
        self.lease_timeout = timeout;
        Ok(self)
    }

    /// Register a [`Processor`] for its `P::Job::KIND` with `workers` concurrent tasks.
    ///
    /// Each `Job::KIND` may only be registered once per runner.
    pub fn register<P: Processor>(mut self, processor: P, workers: usize) -> anyhow::Result<Self> {
        let database = self
            .database
            .clone()
            .context("Runner::new(database) is required to register a Job Processor")?;
        let kind = P::Job::KIND;
        ensure!(!kind.is_empty(), "job kind must not be empty");
        ensure!(workers > 0, "worker count must be positive");
        ensure!(
            self.kinds.insert(kind),
            "job kind already registered: {kind}"
        );
        self.starters.push(Box::new(
            move |join_set, stopped, limiter, poll_interval, lease_timeout| {
                let worker = Arc::new(JobWorker {
                    database,
                    processor,
                    lease_timeout,
                });
                spawn_loop(
                    join_set,
                    &stopped,
                    limiter.as_ref(),
                    poll_interval,
                    kind,
                    &worker,
                    workers,
                );
            },
        ));
        Ok(self)
    }

    /// Register a low-level [`RecordProcessor`] once, using its Rust type name in logs.
    pub fn register_record<P: RecordProcessor>(
        mut self,
        processor: P,
        workers: usize,
    ) -> anyhow::Result<Self> {
        let name = type_name::<P>();
        ensure!(workers > 0, "worker count must be positive");
        ensure!(
            self.record_processors.insert(TypeId::of::<P>()),
            "processor already registered: {name}"
        );
        let processor = Arc::new(processor);
        self.starters.push(Box::new(
            move |join_set, stopped, limiter, poll_interval, _lease_timeout| {
                spawn_loop(
                    join_set,
                    &stopped,
                    limiter.as_ref(),
                    poll_interval,
                    name,
                    &processor,
                    workers,
                );
            },
        ));
        Ok(self)
    }

    /// Stop starting work on shutdown and let current calls finish.
    /// An unexpected worker exit shuts down its siblings and returns an error.
    /// Dropping this future aborts all workers.
    pub async fn run(self, shutdown: impl Future<Output = ()>) -> anyhow::Result<()> {
        ensure!(!self.starters.is_empty(), "no processors registered");
        let (stop, stopped) = watch::channel(false);
        let limiter = self.max_concurrency.map(|n| Arc::new(Semaphore::new(n)));
        let poll_interval = self.poll_interval;
        let lease_timeout = self.lease_timeout;
        let mut workers = JoinSet::new();
        for start in self.starters {
            start(
                &mut workers,
                stopped.clone(),
                limiter.clone(),
                poll_interval,
                lease_timeout,
            );
        }
        tokio::pin!(shutdown);
        let failure = tokio::select! {
            () = &mut shutdown => None,
            result = workers.join_next() => Some(anyhow::anyhow!("worker stopped unexpectedly: {result:?}")),
        };
        let _ = stop.send(true);
        let mut failure = failure;
        while let Some(result) = workers.join_next().await {
            if let Err(error) = result.context("worker panicked during shutdown") {
                failure.get_or_insert(error);
            }
        }
        match failure {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }
}

fn spawn_loop<P: RecordProcessor>(
    join_set: &mut JoinSet<()>,
    stopped: &watch::Receiver<bool>,
    limiter: Option<&Arc<Semaphore>>,
    poll_interval: Duration,
    name: &'static str,
    processor: &Arc<P>,
    workers: usize,
) {
    for _ in 0..workers {
        let processor = processor.clone();
        let mut stopped = stopped.clone();
        let limiter = limiter.cloned();
        join_set.spawn(async move {
            loop {
                if *stopped.borrow() {
                    break;
                }
                let permit = match &limiter {
                    Some(semaphore) => tokio::select! {
                        _ = stopped.changed() => break,
                        permit = semaphore.clone().acquire_owned() => match permit {
                            Ok(permit) => Some(permit),
                            Err(_) => break,
                        },
                    },
                    None => None,
                };
                let result = processor.process_next().await;
                // Release the global slot before yielding or sleeping.
                drop(permit);
                match result {
                    Ok(Step::Processed) => {
                        // Avoid starving other workers.
                        tokio::task::yield_now().await;
                        continue;
                    }
                    Ok(Step::Idle) => {}
                    Err(error) => {
                        tracing::error!(processor = %name, ?error, "processor iteration failed");
                    }
                }
                tokio::select! {
                    _ = stopped.changed() => break,
                    () = tokio::time::sleep(poll_interval) => {}
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::sync::{mpsc, oneshot};

    struct Blocking<const ID: usize> {
        entered: mpsc::UnboundedSender<()>,
        release: Arc<Semaphore>,
        completed: Arc<AtomicUsize>,
    }

    impl<const ID: usize> RecordProcessor for Blocking<ID> {
        async fn process_next(&self) -> anyhow::Result<Step> {
            self.entered.send(())?;
            self.release.acquire().await?.forget();
            self.completed.fetch_add(1, Ordering::SeqCst);
            Ok(Step::Idle)
        }
    }

    #[tokio::test]
    async fn starts_each_processors_workers_and_drains_on_shutdown() -> anyhow::Result<()> {
        tokio::time::timeout(Duration::from_secs(5), async {
            let (entered, mut starts) = mpsc::unbounded_channel();
            let release = Arc::new(Semaphore::new(0));
            let completed = Arc::new(AtomicUsize::new(0));
            let runner = Runner::without_database()
                .poll_interval(Duration::from_secs(60))?
                .register_record(
                    Blocking::<0> {
                        entered: entered.clone(),
                        release: release.clone(),
                        completed: completed.clone(),
                    },
                    1,
                )?
                .register_record(
                    Blocking::<1> {
                        entered: entered.clone(),
                        release: release.clone(),
                        completed: completed.clone(),
                    },
                    2,
                )?;
            let (stop, stopped) = oneshot::channel();
            let (seen, shutdown_seen) = oneshot::channel();
            let task = tokio::spawn(runner.run(async {
                let _ = stopped.await;
                let _ = seen.send(());
            }));
            for _ in 0..3 {
                assert_eq!(starts.recv().await, Some(()));
            }
            stop.send(()).unwrap();
            shutdown_seen.await?;
            assert!(!task.is_finished(), "shutdown must wait for active calls");
            release.add_permits(3);
            task.await??;
            assert_eq!(completed.load(Ordering::SeqCst), 3);
            assert!(starts.try_recv().is_err());
            anyhow::Ok(())
        })
        .await?
    }

    #[tokio::test]
    async fn max_concurrency_caps_total_active_workers() -> anyhow::Result<()> {
        tokio::time::timeout(Duration::from_secs(5), async {
            let (entered, mut starts) = mpsc::unbounded_channel();
            let release = Arc::new(Semaphore::new(0));
            let completed = Arc::new(AtomicUsize::new(0));
            let runner = Runner::without_database()
                .max_concurrency(2)?
                .poll_interval(Duration::from_secs(60))?
                .register_record(
                    Blocking::<0> {
                        entered: entered.clone(),
                        release: release.clone(),
                        completed: completed.clone(),
                    },
                    2,
                )?
                .register_record(
                    Blocking::<1> {
                        entered: entered.clone(),
                        release: release.clone(),
                        completed: completed.clone(),
                    },
                    2,
                )?;
            let (stop, stopped) = oneshot::channel();
            let task = tokio::spawn(runner.run(async {
                let _ = stopped.await;
            }));
            for _ in 0..2 {
                assert_eq!(starts.recv().await, Some(()));
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
            assert!(
                starts.try_recv().is_err(),
                "third worker should be blocked by max_concurrency"
            );
            release.add_permits(2);
            for _ in 0..2 {
                assert_eq!(starts.recv().await, Some(()));
            }
            stop.send(()).unwrap();
            release.add_permits(2);
            task.await??;
            assert_eq!(completed.load(Ordering::SeqCst), 4);
            anyhow::Ok(())
        })
        .await?
    }

    struct Sequence(AtomicUsize);
    impl RecordProcessor for Sequence {
        async fn process_next(&self) -> anyhow::Result<Step> {
            tokio::task::yield_now().await;
            match self.0.fetch_add(1, Ordering::SeqCst) {
                0 => Ok(Step::Processed),
                1 => anyhow::bail!("temporary database failure"),
                _ => Ok(Step::Idle),
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn processed_repeats_immediately_errors_and_idle_wait() -> anyhow::Result<()> {
        struct Shared(Arc<Sequence>);
        impl RecordProcessor for Shared {
            async fn process_next(&self) -> anyhow::Result<Step> {
                self.0.process_next().await
            }
        }
        let sequence = Arc::new(Sequence(AtomicUsize::new(0)));
        let (stop, stopped) = oneshot::channel();
        let task = tokio::spawn(
            Runner::without_database()
                .poll_interval(Duration::from_secs(10))?
                .register_record(Shared(sequence.clone()), 1)?
                .run(async {
                    let _ = stopped.await;
                }),
        );
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }
        assert_eq!(sequence.0.load(Ordering::SeqCst), 2);
        tokio::time::advance(Duration::from_secs(10)).await;
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }
        assert_eq!(sequence.0.load(Ordering::SeqCst), 3);
        tokio::time::advance(Duration::from_secs(10)).await;
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }
        assert_eq!(sequence.0.load(Ordering::SeqCst), 4);
        stop.send(()).unwrap();
        task.await??;
        Ok(())
    }

    struct Panics;
    impl RecordProcessor for Panics {
        async fn process_next(&self) -> anyhow::Result<Step> {
            tokio::task::yield_now().await;
            panic!("broken processor")
        }
    }

    #[tokio::test]
    async fn unexpected_worker_exit_is_reported() -> anyhow::Result<()> {
        let result = Runner::without_database()
            .register_record(Panics, 1)?
            .run(std::future::pending())
            .await;
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("worker stopped unexpectedly")
        );
        Ok(())
    }
}
