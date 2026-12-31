//! Removing an uploaded hotlap, which only its owner may do.

use crate::web::{ApiError, ApiResult, Db, ErrorResponse, extractors::AuthenticatedPlayer};
use axum::{extract::Path, http::StatusCode};

#[utoipa::path(
    delete,
    path = "/api/v1/hotlaps/{hotlap}",
    tag = "hotlaps",
    security(
        ("cookie_session" = []),
        ("personal_access_token" = [])
    ),
    params(
        ("hotlap" = i64, Path, description = "Hotlap identity"),
        ("X-CSRF-Token" = String, Header, description = "Required with cookie-session authentication")
    ),
    responses(
        (status = 204, description = "Hotlap removed"),
        (status = 401, description = "Authentication required", body = ErrorResponse),
        (status = 403, description = "CSRF token missing or invalid", body = ErrorResponse),
        (status = 404, description = "Hotlap not found", body = ErrorResponse)
    )
)]
pub(crate) async fn remove(
    Path(hotlap_id): Path<i64>,
    Db(database): Db,
    AuthenticatedPlayer(player): AuthenticatedPlayer,
) -> ApiResult {
    let _ = lfsplanet_hotlaps::models::Hotlap::delete_owned(&database, hotlap_id, player.id)
        .await?
        .ok_or_else(|| ApiError::not_found("hotlap_not_found", "Hotlap"))?;

    Ok(StatusCode::NO_CONTENT)
}
