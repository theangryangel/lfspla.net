//! Version 1 HTTP endpoints for auth, attachments, countries, tracks,
//! track locations, vehicles, and teams.

mod attachments;
mod auth;
mod countries;
mod teams;
mod track_locations;
mod tracks;
mod vehicles;

use std::sync::Arc;

use axum::extract::FromRef;
pub(crate) use lfsplanet_axum::{
    ApiError, CodeNameSummary, ErrorResponse, ListResponse, PaginatedResponse, PaginationQuery,
    PlayerSummary, TeamSummary, TrackLocationSummary, TrackSummary, VehicleSummary,
    attachments as attachment_summary,
    credentials::{
        AuthenticatedPlayer, browser_player, login, reset_csrf_token, secrets_match, verify_csrf,
    },
};
use lfsplanet_lfs_net_api::OAuthProvider;
use object_store::ObjectStore;
use sea_orm::DatabaseConnection;
use utoipa_axum::router::OpenApiRouter;

/// Dependencies required by core HTTP endpoints.
#[derive(Clone)]
pub struct CoreApiState {
    pub database: DatabaseConnection,
    pub object_store: Arc<dyn ObjectStore>,
    pub oauth: Option<OAuthProvider>,
}

impl FromRef<CoreApiState> for DatabaseConnection {
    fn from_ref(state: &CoreApiState) -> Self {
        state.database.clone()
    }
}

#[cfg(test)]
impl CoreApiState {
    pub(crate) fn for_tests(database: DatabaseConnection) -> Self {
        Self {
            database,
            object_store: Arc::new(object_store::memory::InMemory::new()),
            oauth: None,
        }
    }
}

fn openapi_router() -> OpenApiRouter<CoreApiState> {
    OpenApiRouter::new()
        .merge(auth::router())
        .merge(attachments::router())
        .merge(countries::router())
        .merge(track_locations::router())
        .merge(tracks::router())
        .merge(vehicles::router())
        .merge(teams::router())
}

/// Generates the OpenAPI paths and schemas for core endpoints without requiring runtime state.
pub fn openapi() -> utoipa::openapi::OpenApi {
    openapi_router().split_for_parts().1
}

/// Builds the concrete core HTTP router wired to `state`.
pub fn router(state: CoreApiState) -> axum::Router {
    openapi_router().split_for_parts().0.with_state(state)
}
