//! Resolution of the era named by an API route.

use axum::{
    extract::{FromRef, FromRequestParts, Path},
    http::request::Parts,
};
use lfsplanet_api_core::ApiError;
use sea_orm::DatabaseConnection;
use serde::Deserialize;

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
