//! Public player profiles and competitive summaries.

mod comparison;
mod detail;
pub(super) mod response;
mod search;

use utoipa_axum::{router::OpenApiRouter, routes};

use crate::web::WebState;

pub(super) fn router() -> OpenApiRouter<WebState> {
    OpenApiRouter::new()
        .routes(routes!(search::search))
        .routes(routes!(detail::detail))
        .routes(routes!(comparison::compare))
}
