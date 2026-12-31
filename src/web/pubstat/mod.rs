//! Era-scoped LFSWorld Pubstat compatibility boundary.

mod ch;
mod error;
mod extractors;
mod hl;
mod response;
mod version;
mod wr;

use crate::web::{ApiError, WebState, extractors::Era};
use axum::{Router, extract::State, response::Response, routing::get};
use error::Error;
use extractors::{Action, PubstatQuery};
use response::respond;

/// Builds the Pubstat compatibility HTTP router.
pub(crate) fn router() -> Router<WebState> {
    Router::new()
        .route("/api/pubstat", get(reference))
        .route("/api/pubstat/{era}/get_stat2.php", get(dispatch))
}

async fn reference() -> &'static str {
    include_str!("../../../docs/pubstat/reference.txt")
}

async fn dispatch(
    PubstatQuery {
        version,
        format,
        action,
        compression,
    }: PubstatQuery,
    era: Result<Era, ApiError>,
    State(state): State<WebState>,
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
