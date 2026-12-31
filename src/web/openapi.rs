//! OpenAPI metadata and security scheme definitions.

use utoipa::openapi::{
    ContactBuilder, OpenApi,
    security::{ApiKey, ApiKeyValue, Http, HttpAuthScheme, SecurityScheme},
};

/// Populates shared OpenAPI metadata and security schemes.
pub(crate) fn configure(openapi: &mut OpenApi) {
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
}
