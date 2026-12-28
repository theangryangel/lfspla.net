//! Public background job queue depth and recent throughput.

use crate::api::{ApiError, ApiState, ErrorResponse};
use axum::{Json, extract::State};
use axum_response_cache::CacheLayer;
use lfsplanet_hotlaps::services::{
    rebuild_badges::RebuildEraBadges, validate_hotlap::ValidateHotlap,
};
use lfsplanet_jobs::Job;
use lfsplanet_zinc::MirrorZincReplay;
use serde::Serialize;
use std::time::Duration;
use time::OffsetDateTime;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

const CACHE_TTL: Duration = Duration::from_secs(10);
const RECENT_WINDOW: Duration = Duration::from_hours(1);

struct PublicQueue {
    kind: &'static str,
    label: &'static str,
    description: &'static str,
}

/// Explicit allowlist of job kinds exposed on the public queue status endpoint.
/// Internal or sensitive job kinds must not be added here.
const PUBLIC_QUEUES: &[PublicQueue] = &[
    PublicQueue {
        kind: ValidateHotlap::KIND,
        label: "Hotlap validation",
        description: "Validating uploaded hotlap replays with HLVC.",
    },
    PublicQueue {
        kind: RebuildEraBadges::KIND,
        label: "Era badge rebuilds",
        description: "Recalculating hotlap era badges after leaderboard changes.",
    },
    PublicQueue {
        kind: MirrorZincReplay::KIND,
        label: "ZINC replay mirroring",
        description: "Copying ZINC race replays into archive storage.",
    },
];

#[derive(Serialize, ToSchema)]
pub(crate) struct QueueStatusResponse {
    /// Timestamp when this queue snapshot was captured.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    observed_at: OffsetDateTime,
    /// Duration of the recent throughput window in seconds.
    recent_window_seconds: u64,
    /// Total actionable pending jobs across all public queues.
    total_ready: u64,
    /// Total delayed, debounced, or backoff-scheduled jobs across all public queues.
    total_scheduled: u64,
    /// Total jobs currently running across all public queues.
    total_running: u64,
    /// Per-kind queue depth and recent throughput.
    queues: Vec<QueueKindResponse>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct QueueKindResponse {
    /// Stable job kind identifier.
    kind: String,
    /// Human-readable queue name.
    label: String,
    /// Short summary of what this queue processes.
    description: String,
    /// Pending jobs ready to be claimed now.
    ready: u64,
    /// Pending jobs waiting for a scheduled time (debounce, snooze, or retry backoff).
    scheduled: u64,
    /// Jobs currently executing.
    running: u64,
    /// Earliest `run_at` among ready jobs, if any are waiting.
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime, required)]
    oldest_ready_at: Option<OffsetDateTime>,
    /// Jobs completed successfully within `recent_window_seconds`.
    completed_recent: u64,
    /// Jobs that failed within `recent_window_seconds`.
    failed_recent: u64,
}

pub(super) fn router() -> OpenApiRouter<ApiState> {
    OpenApiRouter::new().routes(routes!(get_queue)).route_layer(
        // This endpoint has no parameters or personalised responses. Ignore
        // query strings so arbitrary URLs cannot grow the cache.
        CacheLayer::with_lifespan_and_keyer(CACHE_TTL, |request: &axum::extract::Request| {
            request.method().clone()
        }),
    )
}

#[utoipa::path(
    get,
    path = "/api/v1/queue",
    operation_id = "get_queue",
    tag = "queue",
    responses(
        (status = 200, description = "Background job queue depth and recent throughput", body = QueueStatusResponse),
        (status = 500, description = "Queue status could not be loaded", body = ErrorResponse)
    )
)]
pub(crate) async fn get_queue(
    State(state): State<ApiState>,
) -> Result<Json<QueueStatusResponse>, ApiError> {
    let kinds: Vec<&str> = PUBLIC_QUEUES.iter().map(|queue| queue.kind).collect();
    let rows = lfsplanet_jobs::queue_stats(&state.database, &kinds, RECENT_WINDOW)
        .await
        .map_err(|error| ApiError::internal(&error, "queue status"))?;
    let observed_at = OffsetDateTime::now_utc();
    let mut total_ready = 0_u64;
    let mut total_scheduled = 0_u64;
    let mut total_running = 0_u64;
    let queues = PUBLIC_QUEUES
        .iter()
        .zip(rows)
        .map(|(meta, row)| {
            total_ready = total_ready.saturating_add(row.ready);
            total_scheduled = total_scheduled.saturating_add(row.scheduled);
            total_running = total_running.saturating_add(row.running);
            QueueKindResponse {
                kind: row.kind,
                label: meta.label.to_owned(),
                description: meta.description.to_owned(),
                ready: row.ready,
                scheduled: row.scheduled,
                running: row.running,
                oldest_ready_at: row.oldest_ready_at,
                completed_recent: row.completed_recent,
                failed_recent: row.failed_recent,
            }
        })
        .collect();
    Ok(Json(QueueStatusResponse {
        observed_at,
        recent_window_seconds: RECENT_WINDOW.as_secs(),
        total_ready,
        total_scheduled,
        total_running,
        queues,
    }))
}
