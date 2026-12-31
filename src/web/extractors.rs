//! Request extractors for database access, validated input, resolved resources, and caller credentials.

pub(crate) use crate::web::credentials::{
    AuthenticatedPlayer, BrowserAuthenticatedPlayer, csrf_token,
};

use std::convert::Infallible;

use axum::{
    Json,
    extract::{FromRef, FromRequest, FromRequestParts, Path, Query, Request},
    http::{StatusCode, request::Parts},
    response::{IntoResponse, Response},
};
use insim_core::vehicle::Vehicle;
use sea_orm::DatabaseConnection;
use serde::{Deserialize, de::DeserializeOwned};
use validator::Validate;

use crate::web::ApiError;

/// Shared database connection extracted from router state via [`FromRef`].
pub struct Db(pub DatabaseConnection);

impl<S> FromRequestParts<S> for Db
where
    S: Send + Sync,
    DatabaseConnection: FromRef<S>,
{
    type Rejection = Infallible;

    fn from_request_parts(
        _parts: &mut Parts,
        state: &S,
    ) -> impl std::future::Future<Output = Result<Self, Self::Rejection>> + Send {
        std::future::ready(Ok(Self(DatabaseConnection::from_ref(state))))
    }
}

/// Deserializes a query string and validates it with [`Validate`].
pub struct ValidQuery<T>(pub T);

impl<S, T> FromRequestParts<S> for ValidQuery<T>
where
    S: Send + Sync,
    T: DeserializeOwned + Validate,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let Query(value) = Query::<T>::from_request_parts(parts, state)
            .await
            .map_err(IntoResponse::into_response)?;
        value
            .validate()
            .map_err(|errors| ApiError::from(errors).into_response())?;
        Ok(Self(value))
    }
}

/// Deserializes a JSON request body and validates it with [`Validate`].
pub struct ValidJson<T>(pub T);

impl<S, T> FromRequest<S> for ValidJson<T>
where
    S: Send + Sync,
    T: DeserializeOwned + Validate,
{
    type Rejection = Response;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        let Json(value) = Json::<T>::from_request(request, state)
            .await
            .map_err(IntoResponse::into_response)?;
        value
            .validate()
            .map_err(|errors| ApiError::from(errors).into_response())?;
        Ok(Self(value))
    }
}

/// A player resolved from the route's `{lfs_username}` path parameter.
pub struct Player(pub lfsplanet_core::models::Player);

#[derive(Deserialize)]
struct PlayerParameter {
    lfs_username: String,
}

impl<S> FromRequestParts<S> for Player
where
    S: Send + Sync,
    DatabaseConnection: FromRef<S>,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let Path(PlayerParameter { lfs_username }) = Path::from_request_parts(parts, state)
            .await
            .map_err(IntoResponse::into_response)?;
        let database = DatabaseConnection::from_ref(state);

        lfsplanet_core::models::Player::find_by_username(&database, &lfs_username)
            .await
            .map_err(ApiError::database)
            .and_then(|player| {
                player.ok_or_else(|| ApiError::not_found("player_not_found", "Player"))
            })
            .map(Self)
            .map_err(IntoResponse::into_response)
    }
}

/// An era resolved from the route's `{era}` path parameter.
pub struct Era(pub lfsplanet_hotlaps::models::Era);

#[derive(Deserialize)]
struct EraParameter {
    era: String,
}

impl<S> FromRequestParts<S> for Era
where
    S: Send + Sync,
    DatabaseConnection: FromRef<S>,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let Path(EraParameter { era }) = Path::from_request_parts(parts, state)
            .await
            .map_err(|error| ApiError::new(error.status(), "invalid_path", error.body_text()))?;
        let database = DatabaseConnection::from_ref(state);

        resolve_era(&database, &era).await.map(Self)
    }
}

/// Loads one era and maps persistence outcomes to the public API contract.
///
/// This deliberately avoids loading the whole catalogue: the schema enforces
/// the structural invariants, while operator writes validate the remaining
/// cross-era invariants under the catalogue advisory lock.
pub async fn resolve_era(
    database: &DatabaseConnection,
    id: &str,
) -> Result<lfsplanet_hotlaps::models::Era, ApiError> {
    let slug = id
        .parse::<lfsplanet_hotlaps::era_slug::EraSlug>()
        .map_err(|_| ApiError::not_found("era_not_found", "Era"))?;
    lfsplanet_hotlaps::models::Era::find_by_slug(database, &slug)
        .await?
        .ok_or_else(|| ApiError::not_found("era_not_found", "Era"))
}

/// Parses a canonical vehicle code, rejecting LFS's infallible `Unknown` sentinel.
pub fn parse_known_vehicle(code: &str) -> Result<Vehicle, ApiError> {
    let vehicle = code
        .to_ascii_uppercase()
        .parse::<Vehicle>()
        .expect("insim_core vehicle parsing is infallible");
    if vehicle == Vehicle::Unknown {
        Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "invalid_vehicle",
            "The vehicle code is invalid",
        ))
    } else {
        Ok(vehicle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web::test_util::TestApp;
    use axum::{
        Router,
        routing::{get, post},
    };
    use serde_json::json;

    #[derive(Debug, Deserialize, Validate)]
    struct SampleInput {
        #[validate(range(min = 1, max = 10))]
        limit: u32,
    }

    async fn query_handler(ValidQuery(input): ValidQuery<SampleInput>) -> String {
        input.limit.to_string()
    }

    async fn json_handler(ValidJson(input): ValidJson<SampleInput>) -> String {
        input.limit.to_string()
    }

    #[tokio::test]
    async fn valid_extractors_accept_valid_and_reject_invalid_inputs() {
        let app = TestApp::from_router(
            Router::new()
                .route("/q", get(query_handler))
                .route("/j", post(json_handler)),
        );

        let ok_q = app.get("/q?limit=5").send().await;
        ok_q.assert_status(StatusCode::OK);
        assert_eq!(ok_q.text(), "5");

        let bad_q = app.get("/q?limit=99").send().await;
        bad_q.assert_status(StatusCode::BAD_REQUEST);
        assert_eq!(bad_q.json()["error"]["code"], "validation_error");

        let ok_j = app.post("/j").json(&json!({ "limit": 3 })).send().await;
        ok_j.assert_status(StatusCode::OK);
        assert_eq!(ok_j.text(), "3");

        let bad_j = app.post("/j").json(&json!({ "limit": 0 })).send().await;
        bad_j.assert_status(StatusCode::BAD_REQUEST);
        assert_eq!(bad_j.json()["error"]["code"], "validation_error");
    }
}
