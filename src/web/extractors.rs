//! Request extractors for resolved API resources and caller credentials.

pub(crate) use crate::web::credentials::{
    AuthenticatedPlayer, BrowserAuthenticatedPlayer, csrf_token,
};

use crate::web::ApiError;
use axum::{
    extract::{FromRef, FromRequestParts, Path},
    http::{StatusCode, request::Parts},
    response::{IntoResponse, Response},
};
use insim_core::vehicle::Vehicle;
use sea_orm::DatabaseConnection;
use serde::Deserialize;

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
        .await
        .map_err(ApiError::database)?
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
