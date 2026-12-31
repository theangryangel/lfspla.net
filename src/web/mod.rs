//! Axum router assembly, middleware, and HTTP boundary models.

pub(crate) mod attachments;
pub(crate) mod credentials;
pub mod error;
pub(crate) mod extractors;
mod middleware;
mod openapi;
pub(crate) mod pagination;
pub mod patch;
pub(crate) mod pubstat;
mod state;
pub(crate) mod summaries;
#[cfg(test)]
pub(crate) mod test_util;
pub mod v1;

pub use error::{ApiError, ApiResult, ErrorResponse, JsonResult};
pub(crate) use extractors::parse_known_vehicle;
pub use extractors::{Db, ValidJson, ValidQuery};
pub(crate) use pagination::{ListResponse, PER_PAGE, PaginatedResponse, PaginationQuery};
pub use patch::Patch;
pub use state::WebState;
pub(crate) use summaries::{
    CodeNameSummary, PlayerSummary, TeamSummary, TrackLocationSummary, TrackSummary, VehicleSummary,
};

use anyhow::Context;
use axum::{Router, http::StatusCode, routing::get};
use lfsplanet_core::storage;
use lfsplanet_lfs_net_api::OAuthProvider;
use sea_orm::DatabaseConnection;
use utoipa_swagger_ui::SwaggerUi;

use crate::{Planet, cli::Args, settings::Settings};

/// Runs the web application until a shutdown signal is received.
pub(crate) async fn run(args: &Args) -> anyhow::Result<()> {
    let planet = Planet::connect(&args.config, 10).await?;
    let router = planet.web_router()?;
    let listener = tokio::net::TcpListener::bind(planet.settings.web.listen)
        .await
        .with_context(|| format!("failed to listen on {}", planet.settings.web.listen))?;

    tracing::info!(listen = %planet.settings.web.listen, "API listening");
    axum::serve(listener, router)
        .with_graceful_shutdown(crate::shutdown_signal()?)
        .await?;
    Ok(())
}

/// Builds the public routes and their OpenAPI document.
fn parts(max_spr_upload_bytes: usize) -> (Router<WebState>, utoipa::openapi::OpenApi) {
    let (v1_router, mut openapi) = v1::router(max_spr_upload_bytes).split_for_parts();
    let router = Router::new().merge(v1_router).merge(pubstat::router());
    openapi::configure(&mut openapi);
    (router, openapi)
}

/// Generates the public API document without starting the HTTP server.
pub(crate) fn openapi() -> utoipa::openapi::OpenApi {
    parts(crate::settings::HotlapSettings::default().max_spr_upload_bytes()).1
}

/// Builds the public routes, including the generated OpenAPI document and Swagger UI.
pub fn router(max_spr_upload_bytes: usize) -> Router<WebState> {
    let (router, openapi) = parts(max_spr_upload_bytes);
    // Disable caching by default: responses may contain private data or tokens.
    router
        .merge(SwaggerUi::new("/api/docs").url("/api/openapi.json", openapi))
        .layer(middleware::no_store())
}

/// Wires the public routes to runtime dependencies and middleware.
pub fn application(database: &DatabaseConnection, settings: &Settings) -> anyhow::Result<Router> {
    let object_store = storage::build(&settings.storage)?;
    let oauth = settings
        .lfs_net
        .client()?
        .map(|client| OAuthProvider::new(client, settings.web.oauth_callback_url().to_string()))
        .transpose()?;
    let state = WebState {
        database: database.clone(),
        oauth,
        object_store,
        hotlaps: settings.hotlaps.clone(),
        site_notice: settings.web.site_notice.clone(),
        zinc_join_url: settings
            .zinc
            .as_ref()
            .and_then(|zinc| zinc.join_url.clone()),
    };

    let router = router(settings.hotlaps.max_spr_upload_bytes())
        .route("/health/live", get(live))
        .route("/health/ready", get(ready))
        .with_state(state);

    Ok(middleware::apply(router, database, &settings.web))
}

async fn live() -> StatusCode {
    StatusCode::NO_CONTENT
}

async fn ready(Db(database): Db) -> ApiResult {
    database.ping().await?;
    Ok(StatusCode::NO_CONTENT)
}
