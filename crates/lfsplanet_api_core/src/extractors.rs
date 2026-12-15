//! Shared Axum extractors for API route crates.

pub use crate::credentials::{AuthenticatedPlayer, BrowserAuthenticatedPlayer};

use crate::ApiError;
use axum::{
    extract::{FromRef, FromRequestParts, Path},
    http::request::Parts,
    response::{IntoResponse, Response},
};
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
