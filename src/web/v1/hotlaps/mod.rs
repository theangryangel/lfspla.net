//! SPR hotlap ingestion and the public hotlap resource.

mod detail;
mod list;
pub(super) mod query;
mod remove;
pub mod response;
mod validate;

use std::collections::HashMap;

use crate::web::{ApiError, WebState, attachments};
use sea_orm::ConnectionTrait;
use utoipa_axum::{router::OpenApiRouter, routes};

/// Loads all SPR attachments referenced by `hotlaps` in one query.
pub(crate) fn load_for_hotlaps<'a, C: ConnectionTrait>(
    database: &'a C,
    hotlaps: impl IntoIterator<Item = &'a lfsplanet_hotlaps::models::Hotlap>,
) -> impl std::future::Future<Output = Result<HashMap<i64, attachments::Attachment>, ApiError>> + Send + 'a
{
    attachments::load(
        database,
        hotlaps
            .into_iter()
            .filter_map(|hotlap| hotlap.spr_attachment_id),
    )
}

/// Hotlap routes. Handlers check ownership where needed.
/// Uploads use `/eras/{era}/hotlaps`.
pub(super) fn router() -> OpenApiRouter<WebState> {
    OpenApiRouter::new()
        .routes(routes!(list::list))
        .routes(routes!(detail::detail))
        .routes(routes!(remove::remove))
        .routes(routes!(validate::validate_for_testing))
}
