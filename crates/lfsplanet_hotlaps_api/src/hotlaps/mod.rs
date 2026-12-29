//! SPR hotlap ingestion and the public hotlap resource.

mod detail;
mod list;
pub(super) mod query;
mod remove;
pub mod response;
mod validate;

use utoipa_axum::{router::OpenApiRouter, routes};

use crate::HotlapsApiState;

/// Hotlap routes. Handlers check ownership where needed.
/// Uploads use `/eras/{era}/hotlaps`.
pub(super) fn router() -> OpenApiRouter<HotlapsApiState> {
    OpenApiRouter::new()
        .routes(routes!(list::list))
        .routes(routes!(detail::detail))
        .routes(routes!(remove::remove))
        .routes(routes!(validate::validate_for_testing))
}
