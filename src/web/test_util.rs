//! Fluent HTTP test client for exercising `crate::web` routers without a socket.

use std::sync::Arc;

use axum::{
    Router,
    body::{Body, Bytes, to_bytes},
    http::{HeaderMap, HeaderName, HeaderValue, Method, Request, StatusCode, header},
};
use sea_orm::DatabaseConnection;
use serde::Serialize;
use serde_json::Value;
use tower::ServiceExt;
use tower_sessions::{MemoryStore, Session};

use crate::web::WebState;

const MAX_TEST_BODY_BYTES: usize = 1024 * 1024;

/// In-process HTTP test harness wrapping an Axum [`Router`].
#[derive(Clone)]
pub(crate) struct TestApp {
    router: Router,
    attach_default_session: bool,
}

impl TestApp {
    /// Builds the full public router (including default `no-store` middleware) with `state`.
    pub(crate) fn new(state: WebState) -> Self {
        let max_bytes = state.hotlaps.max_spr_upload_bytes();
        Self {
            router: crate::web::router(max_bytes).with_state(state),
            attach_default_session: true,
        }
    }

    /// Builds [`TestApp`] with [`WebState::for_tests`] backed by `database`.
    pub(crate) fn for_database(database: DatabaseConnection) -> Self {
        Self::new(WebState::for_tests(database))
    }

    /// Wraps a custom router directly (for isolated extractor or sub-router tests).
    pub(crate) fn from_router(router: Router) -> Self {
        Self {
            router,
            attach_default_session: false,
        }
    }

    pub(crate) fn get(&self, uri: impl Into<String>) -> RequestBuilder<'_> {
        self.request(Method::GET, uri)
    }

    pub(crate) fn post(&self, uri: impl Into<String>) -> RequestBuilder<'_> {
        self.request(Method::POST, uri)
    }

    pub(crate) fn put(&self, uri: impl Into<String>) -> RequestBuilder<'_> {
        self.request(Method::PUT, uri)
    }

    pub(crate) fn patch(&self, uri: impl Into<String>) -> RequestBuilder<'_> {
        self.request(Method::PATCH, uri)
    }

    pub(crate) fn delete(&self, uri: impl Into<String>) -> RequestBuilder<'_> {
        self.request(Method::DELETE, uri)
    }

    pub(crate) fn request(&self, method: Method, uri: impl Into<String>) -> RequestBuilder<'_> {
        RequestBuilder {
            app: self,
            method,
            uri: uri.into(),
            headers: HeaderMap::new(),
            session: None,
            body: Body::empty(),
        }
    }

    /// Sends a `GET` request and decodes the response body as JSON.
    pub(crate) async fn get_json(&self, uri: impl Into<String>) -> (StatusCode, Value) {
        let response = self.get(uri).send().await;
        (response.status(), response.json())
    }
}

/// Creates a logged-in in-memory browser session and returns `(session, csrf_token)`.
pub(crate) async fn browser_session(player_id: i64) -> anyhow::Result<(Session, String)> {
    let session = Session::new(None, Arc::new(MemoryStore::default()), None);
    crate::web::credentials::login(&session, player_id).await?;
    let csrf = crate::web::credentials::csrf_token(&session).await?;
    Ok((session, csrf))
}

/// Builder for a single in-process HTTP request against a [`TestApp`].
pub(crate) struct RequestBuilder<'a> {
    app: &'a TestApp,
    method: Method,
    uri: String,
    headers: HeaderMap,
    session: Option<Session>,
    body: Body,
}

impl RequestBuilder<'_> {
    /// Attaches a `Bearer` personal access token.
    pub(crate) fn bearer(mut self, token: &str) -> Self {
        self.headers.insert(
            header::AUTHORIZATION,
            HeaderValue::from_str(&format!("Bearer {token}")).expect("valid bearer header"),
        );
        self
    }

    /// Attaches an `X-CSRF-Token` header.
    pub(crate) fn csrf(mut self, token: &str) -> Self {
        self.headers.insert(
            HeaderName::from_static("x-csrf-token"),
            HeaderValue::from_str(token).expect("valid csrf header"),
        );
        self
    }

    /// Attaches an arbitrary HTTP request header.
    pub(crate) fn header(mut self, name: &'static str, value: &str) -> Self {
        self.headers.insert(
            HeaderName::from_static(name),
            HeaderValue::from_str(value).expect("valid header value"),
        );
        self
    }

    /// Uses a specific in-memory [`Session`] instead of a fresh empty one.
    pub(crate) fn session(mut self, session: Session) -> Self {
        self.session = Some(session);
        self
    }

    /// Sets a JSON request body and `Content-Type: application/json`.
    pub(crate) fn json(mut self, value: &impl Serialize) -> Self {
        let bytes = serde_json::to_vec(value).expect("serialize test JSON body");
        self.headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
        self.body = Body::from(bytes);
        self
    }

    /// Executes the request against the router and buffers the full response.
    pub(crate) async fn send(self) -> TestResponse {
        let mut builder = Request::builder().method(&self.method).uri(&self.uri);
        for (name, value) in &self.headers {
            builder = builder.header(name, value);
        }
        if let Some(session) = self.session {
            builder = builder.extension(session);
        } else if self.app.attach_default_session {
            let session = Session::new(None, Arc::new(MemoryStore::default()), None);
            builder = builder.extension(session);
        }
        let request = builder.body(self.body).expect("build test request");
        let response = self
            .app
            .router
            .clone()
            .oneshot(request)
            .await
            .expect("router service is infallible");
        let status = response.status();
        let headers = response.headers().clone();
        let body = to_bytes(response.into_body(), MAX_TEST_BODY_BYTES)
            .await
            .expect("read test response body");
        TestResponse {
            method: self.method,
            uri: self.uri,
            status,
            headers,
            body,
        }
    }
}

/// Buffered HTTP response returned by [`RequestBuilder::send`].
pub(crate) struct TestResponse {
    method: Method,
    uri: String,
    status: StatusCode,
    headers: HeaderMap,
    body: Bytes,
}

impl TestResponse {
    pub(crate) fn status(&self) -> StatusCode {
        self.status
    }

    pub(crate) fn headers(&self) -> &HeaderMap {
        &self.headers
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        &self.body
    }

    pub(crate) fn text(&self) -> &str {
        std::str::from_utf8(&self.body).expect("response body is valid UTF-8")
    }

    pub(crate) fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or_else(|error| {
            panic!(
                "{} {} returned invalid JSON ({error}): {}",
                self.method,
                self.uri,
                String::from_utf8_lossy(&self.body)
            )
        })
    }

    pub(crate) fn json_or_null(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }

    #[track_caller]
    pub(crate) fn assert_status(&self, expected: StatusCode) -> &Self {
        assert_eq!(
            self.status,
            expected,
            "{} {}: {}",
            self.method,
            self.uri,
            String::from_utf8_lossy(&self.body)
        );
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::routing::{delete, patch, put};

    #[tokio::test]
    async fn verb_shorthands_dispatch_matching_methods() {
        let app = TestApp::from_router(
            Router::new()
                .route("/item", put(|| async { "put" }))
                .route("/item", patch(|| async { "patch" }))
                .route("/item", delete(|| async { StatusCode::NO_CONTENT })),
        );
        assert_eq!(app.put("/item").send().await.text(), "put");
        assert_eq!(app.patch("/item").send().await.text(), "patch");
        app.delete("/item")
            .send()
            .await
            .assert_status(StatusCode::NO_CONTENT);
    }
}
