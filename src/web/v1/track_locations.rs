//! Public locations and their authored catalogue metadata.

use crate::web::{
    ApiError, Db, ErrorResponse, JsonResult, ListResponse, TrackLocationSummary, WebState,
    attachments as attachment_summary,
};
use axum::{Json, extract::Path};
use utoipa_axum::{router::OpenApiRouter, routes};
pub(crate) fn router() -> OpenApiRouter<WebState> {
    OpenApiRouter::new()
        .routes(routes!(list_track_locations))
        .routes(routes!(get_track_location))
}

#[utoipa::path(
    get,
    path = "/api/v1/track-locations",
    operation_id = "list_track_locations",
    tag = "track-locations",
    responses(
        (status = 200, description = "Track locations in display order", body = ListResponse<TrackLocationSummary>),
        (status = 500, description = "Locations could not be loaded", body = ErrorResponse)
    )
)]
pub(crate) async fn list_track_locations(
    Db(database): Db,
) -> JsonResult<ListResponse<TrackLocationSummary>> {
    let mut locations = TrackLocationSummary::load(&database)
        .await?
        .into_values()
        .collect::<Vec<_>>();
    locations.sort_by(|a, b| {
        a.sequence
            .cmp(&b.sequence)
            .then_with(|| a.code.cmp(&b.code))
    });
    Ok(Json(ListResponse::from(locations)))
}

#[utoipa::path(
    get,
    path = "/api/v1/track-locations/{code}",
    operation_id = "get_track_location",
    tag = "track-locations",
    params(("code" = String, Path, description = "Location code")),
    responses(
        (status = 200, description = "Track location metadata", body = TrackLocationSummary),
        (status = 404, description = "Location not found", body = ErrorResponse),
        (status = 500, description = "Location could not be loaded", body = ErrorResponse)
    )
)]
pub(crate) async fn get_track_location(
    Path(code): Path<String>,
    Db(database): Db,
) -> JsonResult<TrackLocationSummary> {
    use sea_orm::EntityTrait;
    let location =
        lfsplanet_core::models::track::location::Entity::find_by_id(code.to_ascii_uppercase())
            .one(&database)
            .await?
            .ok_or_else(|| ApiError::not_found("track_location_not_found", "Track location"))?;
    let attachments = attachment_summary::load(&database, location.image_attachment_id).await?;
    Ok(Json(TrackLocationSummary::from_record(
        location,
        &attachments,
    )))
}
