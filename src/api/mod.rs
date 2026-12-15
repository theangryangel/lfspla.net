//! axum router assembly and HTTP boundary models.

pub mod v1;

mod auth;
pub(crate) mod patch;
mod state;

pub(crate) mod extractors;

pub use lfsplanet_api_core::{ApiError, ErrorResponse};
pub(crate) use lfsplanet_api_core::{ListResponse, PaginatedResponse, PaginationQuery};
pub use state::ApiState;

use crate::{cli::Args, settings::Settings};
use anyhow::Context;
use axum::{
    Router,
    body::Body,
    http::{HeaderValue, StatusCode, header},
    routing::get,
};
use lfsplanet_core::{db, storage};
use lfsplanet_lfs_net_api::OAuthProvider;
use sea_orm::DatabaseConnection;
use time::Duration;
use tower_http::{
    compression::{
        CompressionLayer,
        predicate::{DefaultPredicate, NotForContentType, Predicate},
    },
    set_header::SetResponseHeaderLayer,
    timeout::TimeoutLayer,
    trace::TraceLayer,
};
use tower_sessions::{
    Expiry, SessionManagerLayer,
    cookie::{Key, SameSite},
};
use tower_sessions_sqlx_store::PostgresStore;
use utoipa::openapi::{
    ContactBuilder,
    security::{ApiKey, ApiKeyValue, Http, HttpAuthScheme, SecurityScheme},
};
use utoipa_swagger_ui::SwaggerUi;

/// Runs the web application until a shutdown signal is received.
pub(crate) async fn run(args: &Args) -> anyhow::Result<()> {
    let settings = Settings::load(&args.config)?;
    let database = db::connect(&settings.database, 10).await?;

    let app = application(&database, &settings)?;
    let listener = tokio::net::TcpListener::bind(settings.web.listen)
        .await
        .with_context(|| format!("failed to listen on {}", settings.web.listen))?;

    tracing::info!(listen = %settings.web.listen, "API listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

async fn shutdown_signal() {
    if let Err(error) = tokio::signal::ctrl_c().await {
        tracing::error!(?error, "failed to install shutdown signal handler");
    }
}

/// Builds the public routes and their OpenAPI document.
fn parts(max_spr_upload_bytes: usize) -> (Router<ApiState>, utoipa::openapi::OpenApi) {
    let (v1_router, mut openapi) = v1::router().merge(auth::router()).split_for_parts();
    openapi.merge(lfsplanet_api_hotlaps::openapi(max_spr_upload_bytes));
    openapi.merge(lfsplanet_api_zinc::openapi());
    let router = Router::new().merge(v1_router);

    openapi.info.title = "lfspla.net API".into();
    openapi.info.version = env!("CARGO_PKG_VERSION").into();
    openapi.info.description = Some(
        "Public HTTP API for lfspla.net, a community hotlap leaderboard for \
         Live for Speed.\n\nAnonymous access is read-only. \
         Writing requires a session cookie or a personal access token.\n\n\
         A separate [LFSWorld Pubstat compatibility API](/api/pubstat) provides \
         era-scoped hotlap, chart, and world-record exports."
            .into(),
    );
    openapi.info.contact = Some(
        ContactBuilder::new()
            .name("lfspla.net contributors".into())
            .url(env!("CARGO_PKG_HOMEPAGE").into())
            .build(),
    );
    let components = openapi.components.get_or_insert_default();
    components.add_security_scheme(
        "cookie_session",
        SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::new("lfsplanet.sid"))),
    );
    components.add_security_scheme(
        "personal_access_token",
        SecurityScheme::Http(Http::new(HttpAuthScheme::Bearer)),
    );

    (router, openapi)
}

/// Generates the public API document without starting the HTTP server.
pub(crate) fn openapi() -> utoipa::openapi::OpenApi {
    parts(crate::settings::HotlapSettings::default().max_spr_upload_bytes()).1
}

/// Builds the public routes, including the generated OpenAPI document and Swagger UI.
pub fn router(max_spr_upload_bytes: usize) -> Router<ApiState> {
    let (router, openapi) = parts(max_spr_upload_bytes);
    // Disable caching by default: responses may contain private data or tokens.
    router
        .merge(SwaggerUi::new("/api/docs").url("/api/openapi.json", openapi))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
}

/// Wires the public routes to runtime dependencies and middleware.
pub fn application(database: &DatabaseConnection, settings: &Settings) -> anyhow::Result<Router> {
    let object_store = storage::build(&settings.storage)?;
    let oauth = settings
        .lfs_net
        .client()?
        .map(|client| OAuthProvider::new(client, settings.web.oauth_callback_url().to_string()))
        .transpose()?;
    let state = ApiState {
        database: database.clone(),
        oauth: oauth.clone(),
        object_store,
        hotlaps: settings.hotlaps.clone(),
        site_notice: settings.web.site_notice.clone(),
        zinc_join_url: settings
            .zinc
            .as_ref()
            .and_then(|zinc| zinc.join_url.clone()),
    };

    // Share SeaORM's SQLx 0.9 connection pool with the session store.
    let session_store = PostgresStore::new(database.get_postgres_connection_pool().clone());
    let session_layer = SessionManagerLayer::new(session_store)
        .with_name("lfsplanet.sid")
        .with_http_only(true)
        .with_same_site(SameSite::Lax)
        .with_path("/")
        .with_secure(settings.web.cookie_secure)
        .with_expiry(Expiry::OnInactivity(Duration::days(7)))
        // Reads count as activity too; otherwise active users expire seven
        // days after the last write that actually changed session data.
        .with_always_save(true)
        .with_private(Key::from(settings.web.session_key.as_slice()));
    let hotlaps_router = lfsplanet_api_hotlaps::router(lfsplanet_api_hotlaps::HotlapsApiState {
        database: database.clone(),
        object_store: state.object_store.clone(),
        hotlaps: settings.hotlaps.clone(),
    })
    .layer(SetResponseHeaderLayer::if_not_present(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    ));
    let pubstat_router = lfsplanet_api_pubstat::router(lfsplanet_api_pubstat::PubstatApiState {
        database: database.clone(),
    })
    .layer(SetResponseHeaderLayer::if_not_present(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    ));
    let zinc_router = lfsplanet_api_zinc::router(lfsplanet_api_zinc::ZincApiState {
        database: database.clone(),
    })
    .layer(SetResponseHeaderLayer::if_not_present(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    ));
    let app = router(settings.hotlaps.max_spr_upload_bytes())
        .route("/health/live", get(live))
        .route("/health/ready", get(ready))
        .with_state(state)
        .merge(hotlaps_router)
        .merge(pubstat_router)
        .merge(zinc_router)
        .layer(
            TraceLayer::new_for_http().make_span_with(|request: &axum::http::Request<Body>| {
                // Omit OAuth query secrets and redact shareable invitation secrets.
                let path = request.uri().path();
                let path = if path.starts_with("/api/v1/team-invites/") {
                    "/api/v1/team-invites/[redacted]"
                } else if path.starts_with("/teams/join/") {
                    "/teams/join/[redacted]"
                } else {
                    path
                };
                tracing::debug_span!(
                    "http_request",
                    method = %request.method(),
                    path,
                    version = ?request.version(),
                )
            }),
        )
        .layer(session_layer)
        .layer(CompressionLayer::new().compress_when(compressible()))
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            settings.web.http_request_timeout.duration(),
        ));

    Ok(app)
}

/// Skip compression for replay downloads to keep Content-Length for progress
/// reporting, and for Pubstat's precompressed binary payloads.
/// Caddy serves the frontend's precompressed files separately.
fn compressible() -> impl Predicate {
    DefaultPredicate::new().and(NotForContentType::const_new("application/octet-stream"))
}

async fn live() -> StatusCode {
    StatusCode::NO_CONTENT
}

async fn ready(
    axum::extract::State(state): axum::extract::State<ApiState>,
) -> Result<StatusCode, ApiError> {
    state.database.ping().await.map_err(ApiError::database)?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compresses(content_type: &str) -> bool {
        let response = axum::http::Response::builder()
            .header(axum::http::header::CONTENT_TYPE, content_type)
            .body(axum::body::Body::from("x".repeat(1024)))
            .expect("response builds");
        compressible().should_compress(&response)
    }

    #[test]
    fn json_is_compressed_but_replay_downloads_keep_their_length() {
        assert!(compresses("application/json"));
        // Compressing would strip Content-Length and Accept-Ranges, costing
        // downloads their progress reporting and resumability.
        assert!(!compresses("application/octet-stream"));
    }

    #[test]
    fn every_operation_id_is_unique() {
        const METHODS: [&str; 7] = ["get", "put", "post", "delete", "options", "head", "patch"];

        let (_, document) =
            parts(crate::settings::HotlapSettings::default().max_spr_upload_bytes());
        let mut seen = std::collections::HashMap::new();

        for (path, item) in document.paths.paths {
            let item = serde_json::to_value(item).expect("path item serialises");
            for method in METHODS {
                let Some(operation) = item.get(method) else {
                    continue;
                };
                let id = operation["operationId"]
                    .as_str()
                    .unwrap_or_else(|| panic!("{method} {path} has no operationId"));
                if let Some(previous) = seen.insert(id.to_owned(), format!("{method} {path}")) {
                    panic!("operationId `{id}` is used by both {previous} and {method} {path}");
                }
            }
        }
    }

    #[test]
    fn collections_are_wrapped_in_an_envelope() {
        let (_, document) =
            parts(crate::settings::HotlapSettings::default().max_spr_upload_bytes());
        let document = serde_json::to_value(document).unwrap();
        let paths = document["paths"].as_object().unwrap();
        for (path, item) in paths {
            let Some(schema) = item.pointer("/get/responses/200/content/application~1json/schema")
            else {
                continue;
            };
            let schema = schema["$ref"].as_str().map_or(schema, |reference| {
                document
                    .pointer(reference.strip_prefix('#').unwrap())
                    .unwrap()
            });
            assert_ne!(schema["type"], "array", "{path} returns a bare array");
        }
    }
}
