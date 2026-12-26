# lfsplanet_jobs

PostgreSQL-backed background jobs and concurrent worker runner.

## Defining and running a job

Implement [`Job`] on a serializable payload struct and [`Processor`] on the
handler that owns its runtime dependencies:

```ignore
#[derive(serde::Serialize, serde::Deserialize)]
struct SendDigest {
    player_id: i64,
}

impl lfsplanet_jobs::Job for SendDigest {
    const KIND: &'static str = "digest.send";
}
```

Enqueue jobs inside any SeaORM connection or transaction with
[`enqueue`] or [`enqueue_with_options`]. Register processors on [`Runner`] with
a per-processor worker count and optional per-process [`Runner::max_concurrency`],
[`Runner::poll_interval`], and [`Runner::lease_timeout`].

Each `Job::KIND` may only be registered once per runner. Active jobs
(`pending` or `running`) with the same `(kind, identity_key)` are deduplicated;
`done` and `failed` jobs are ignored.

## Tests

Run `cargo test -p lfsplanet_jobs` for unit tests, or
`cargo test -p lfsplanet_jobs --features test-database` with PostgreSQL running.
