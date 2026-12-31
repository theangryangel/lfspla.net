//! HTTP middleware layers for tracing, sessions, compression, caching, and timeouts.

use axum::{
    Router,
    body::Body,
    http::{HeaderValue, StatusCode, header},
};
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

use crate::settings::WebSettings;

/// Defaults every response to `Cache-Control: no-store` unless a route sets its own header.
pub(crate) fn no_store() -> SetResponseHeaderLayer<HeaderValue> {
    SetResponseHeaderLayer::if_not_present(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    )
}

/// Applies the full production middleware stack to an assembled router.
pub(crate) fn apply(
    router: Router,
    database: &DatabaseConnection,
    settings: &WebSettings,
) -> Router {
    // Share SeaORM's SQLx 0.9 connection pool with the session store.
    let session_store = PostgresStore::new(database.get_postgres_connection_pool().clone());
    let session_layer = SessionManagerLayer::new(session_store)
        .with_name("lfsplanet.sid")
        .with_http_only(true)
        .with_same_site(SameSite::Lax)
        .with_path("/")
        .with_secure(settings.cookie_secure)
        .with_expiry(Expiry::OnInactivity(Duration::days(7)))
        // Reads count as activity too; otherwise active users expire seven
        // days after the last write that actually changed session data.
        .with_always_save(true)
        .with_private(Key::from(settings.session_key.as_slice()));

    router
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
            settings.http_request_timeout.duration(),
        ))
}

/// Skip compression for replay downloads to keep Content-Length for progress
/// reporting, and for Pubstat's precompressed binary payloads.
/// Caddy serves the frontend's precompressed files separately.
fn compressible() -> impl Predicate {
    DefaultPredicate::new().and(NotForContentType::const_new("application/octet-stream"))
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
}
