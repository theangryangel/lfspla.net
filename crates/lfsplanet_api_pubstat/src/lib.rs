//! Era-scoped LFSWorld Pubstat compatibility boundary.

mod ch;
mod error;
mod extractors;
mod hl;
mod response;
mod version;
mod wr;

use axum::{
    Router,
    extract::{FromRequestParts, Path, State},
    http::request::Parts,
    response::Response,
    routing::get,
};
use error::Error;
use extractors::{Action, PubstatQuery};
use lfsplanet_api_core::ApiError;
use response::respond;
use sea_orm::DatabaseConnection;
use serde::Deserialize;

/// Dependencies required by Pubstat HTTP endpoints.
#[derive(Clone)]
pub struct PubstatApiState {
    pub database: DatabaseConnection,
}

/// Builds the concrete Pubstat HTTP router wired to `state`.
pub fn router(state: PubstatApiState) -> Router {
    Router::new()
        .route("/api/pubstat", get(reference))
        .route("/api/pubstat/{era}/get_stat2.php", get(dispatch))
        .with_state(state)
}

async fn reference() -> &'static str {
    include_str!("../../../docs/pubstat/reference.txt")
}

struct Era(lfsplanet_hotlaps::models::Era);

#[derive(Deserialize)]
struct EraParameter {
    era: String,
}

impl FromRequestParts<PubstatApiState> for Era {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &PubstatApiState,
    ) -> Result<Self, Self::Rejection> {
        let Path(EraParameter { era }) = Path::from_request_parts(parts, state)
            .await
            .map_err(|error| ApiError::new(error.status(), "invalid_path", error.body_text()))?;
        let slug = era
            .parse::<lfsplanet_hotlaps::era_slug::EraSlug>()
            .map_err(|_| ApiError::not_found("era_not_found", "Era"))?;
        lfsplanet_hotlaps::models::Era::find_by_slug(&state.database, &slug)
            .await
            .map_err(ApiError::database)?
            .map(Self)
            .ok_or_else(|| ApiError::not_found("era_not_found", "Era"))
    }
}

async fn dispatch(
    PubstatQuery {
        version,
        format,
        action,
        compression,
    }: PubstatQuery,
    era: Result<Era, ApiError>,
    State(state): State<PubstatApiState>,
) -> Result<Response, Error> {
    let Era(era) = era.map_err(Error::from)?;
    match action {
        Action::Hotlaps(query) => respond(
            format,
            compression,
            &hl::get(version, &state.database, &era, query).await?,
        ),
        Action::Chart(query) => respond(
            format,
            compression,
            &ch::get(version, &state.database, &era, query).await?,
        ),
        Action::WorldRecords(query) => respond(
            format,
            compression,
            &wr::get(version, &state.database, &era, query).await?,
        ),
        action => Err(action.rejection()),
    }
}

#[cfg(test)]
mod tests;
