//! Track metadata endpoints scoped to an era.

use crate::{ApiError, ErrorResponse, HotlapsApiState, ListResponse, extractors as extract};
use crate::{TrackLocationSummary, parse_known_vehicle};
use axum::{
    Json,
    extract::{Query, State},
};
pub(crate) use lfsplanet_api_core::TrackSummary;
use lfsplanet_core::models::track::TrackOrder;
use serde::Deserialize;
use utoipa::IntoParams;
use utoipa_axum::{router::OpenApiRouter, routes};

/// Narrowing for the era track catalogue.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct TrackSearchQuery {
    /// Restrict tracks to those paired with this canonical vehicle.
    vehicle: Option<String>,
    /// Only combinations included in rankings of this discipline.
    discipline: Option<lfsplanet_hotlaps::hotlap_discipline::HotLapDiscipline>,
}

/// Builds era-scoped track routes.
pub(super) fn router() -> OpenApiRouter<HotlapsApiState> {
    OpenApiRouter::new().routes(routes!(list_for_era))
}

#[utoipa::path(
    get,
    path = "/api/v1/eras/{era}/tracks",
    operation_id = "list_era_tracks",
    tag = "tracks",
    params(
        ("era" = String, Path, description = "Era slug"),
        TrackSearchQuery,
    ),
    responses(
        (status = 200, description = "Tracks available in the era", body = ListResponse<TrackSummary>),
        (status = 400, description = "Invalid vehicle code", body = ErrorResponse),
        (status = 404, description = "Era was not found", body = ErrorResponse)
    )
)]
pub(crate) async fn list_for_era(
    extract::Era(era): extract::Era,
    State(state): State<HotlapsApiState>,
    Query(query): Query<TrackSearchQuery>,
) -> Result<Json<ListResponse<TrackSummary>>, ApiError> {
    let vehicle = query
        .vehicle
        .as_deref()
        .filter(|code| !code.is_empty())
        .map(parse_known_vehicle)
        .transpose()?;
    let tracks = era
        .tracks_for_vehicle(vehicle.as_ref(), query.discipline)
        .in_catalogue_order()
        .all(&state.database)
        .await?;
    let attachments = crate::attachments::load(
        &state.database,
        tracks
            .iter()
            .flat_map(|track| [track.image_attachment_id, track.outline_attachment_id])
            .flatten(),
    )
    .await?;
    let locations = TrackLocationSummary::load(&state.database).await?;
    Ok(Json(ListResponse::from(
        tracks
            .into_iter()
            .map(|track| TrackSummary::from_record(track, &attachments, &locations))
            .collect::<Result<Vec<_>, _>>()?,
    )))
}
