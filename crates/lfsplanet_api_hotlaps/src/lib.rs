//! Version 1 HTTP endpoints for hotlaps, eras, charts, rankings, and world records.

pub mod era_extractor;
pub mod eras;
pub mod hotlaps;

pub(crate) mod extractors {
    pub(crate) use crate::era_extractor::{Era, resolve_era};
    pub(crate) use lfsplanet_api_core::extractors::AuthenticatedPlayer;
}

use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::FromRef;
use lfsplanet_api_core::attachments::Attachment;
pub(crate) use lfsplanet_api_core::{
    ApiError, ErrorResponse, ListResponse, PER_PAGE, PaginatedResponse, PaginationQuery,
    PlayerSummary, TeamSummary, TrackLocationSummary, attachments, parse_known_vehicle,
};
pub(crate) use lfsplanet_core::ordering::Ordering;
use lfsplanet_hotlaps::settings::HotlapSettings;
use object_store::ObjectStore;
use sea_orm::{
    AccessMode, ConnectionTrait, DatabaseConnection, DatabaseTransaction, IsolationLevel,
    TransactionTrait,
};
use utoipa_axum::router::OpenApiRouter;

pub use era_extractor::{Era, resolve_era};
pub use hotlaps::response::Hotlap;

/// Dependencies required by hotlaps and eras HTTP endpoints.
#[derive(Clone)]
pub struct HotlapsApiState {
    pub database: DatabaseConnection,
    pub object_store: Arc<dyn ObjectStore>,
    pub hotlaps: HotlapSettings,
}

impl FromRef<HotlapsApiState> for DatabaseConnection {
    fn from_ref(state: &HotlapsApiState) -> Self {
        state.database.clone()
    }
}

impl HotlapsApiState {
    /// Starts a read-only `REPEATABLE READ` transaction so paginated queries and
    /// their totals observe the same snapshot.
    pub(crate) async fn read_transaction(&self) -> Result<DatabaseTransaction, ApiError> {
        Ok(self
            .database
            .begin_with_config(
                Some(IsolationLevel::RepeatableRead),
                Some(AccessMode::ReadOnly),
            )
            .await?)
    }
}

#[cfg(test)]
impl HotlapsApiState {
    /// Test state with an in-memory object store and default settings.
    pub(crate) fn for_tests(database: DatabaseConnection) -> Self {
        Self {
            database,
            object_store: Arc::new(object_store::memory::InMemory::new()),
            hotlaps: HotlapSettings::default(),
        }
    }
}

#[cfg(test)]
pub(crate) async fn get_json(
    app: &axum::Router,
    path: &str,
) -> (axum::http::StatusCode, serde_json::Value) {
    use tower::ServiceExt;

    let session =
        tower_sessions::Session::new(None, Arc::new(tower_sessions::MemoryStore::default()), None);
    let response = app
        .clone()
        .oneshot(
            axum::http::Request::builder()
                .uri(path)
                .extension(session)
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

/// Loads all SPR and RAF attachments referenced by `hotlaps` in one query.
pub(crate) fn load_for_hotlaps<'a, C: ConnectionTrait>(
    database: &'a C,
    hotlaps: impl IntoIterator<Item = &'a lfsplanet_hotlaps::models::Hotlap>,
) -> impl std::future::Future<Output = Result<HashMap<i64, Attachment>, ApiError>> + Send + 'a {
    attachments::load(
        database,
        hotlaps
            .into_iter()
            .flat_map(|hotlap| [hotlap.spr_attachment_id, hotlap.raf_attachment_id])
            .flatten(),
    )
}

fn openapi_router(max_spr_upload_bytes: usize) -> OpenApiRouter<HotlapsApiState> {
    OpenApiRouter::new()
        .merge(eras::router(max_spr_upload_bytes))
        .merge(hotlaps::router())
}

/// Generates the OpenAPI paths and schemas for hotlaps and eras endpoints without requiring runtime state.
pub fn openapi(max_spr_upload_bytes: usize) -> utoipa::openapi::OpenApi {
    openapi_router(max_spr_upload_bytes).split_for_parts().1
}

/// Builds the concrete hotlaps and eras HTTP router wired to `state`.
pub fn router(state: HotlapsApiState) -> axum::Router {
    let max_bytes = state.hotlaps.max_spr_upload_bytes();
    openapi_router(max_bytes)
        .split_for_parts()
        .0
        .with_state(state)
}
