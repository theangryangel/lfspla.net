//! Public track catalogue, independent of era chart selections.

use crate::api::{ApiError, ApiState, ErrorResponse, PaginatedResponse, PaginationQuery};
use axum::{
    Json,
    extract::{Query, State},
};
use lfsplanet_core::models::track::{Entity, TrackFilter, TrackOrder};
use sea_orm::{ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter, QuerySelect};
use serde::Deserialize;
use utoipa::IntoParams;
use utoipa_axum::{router::OpenApiRouter, routes};

use super::{eras::tracks::TrackSummary, track_locations::TrackLocationSummary};

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct TrackQuery {
    /// Case-insensitive track code or name search. Omit to browse all configurations.
    q: Option<String>,
    /// Restrict configurations to this location code.
    location: Option<String>,
}

pub(crate) fn router() -> OpenApiRouter<ApiState> {
    OpenApiRouter::new().routes(routes!(list_tracks))
}

#[utoipa::path(
    get,
    path = "/api/v1/tracks",
    operation_id = "list_tracks",
    tag = "tracks",
    params(TrackQuery, PaginationQuery),
    responses(
        (status = 200, description = "Canonical track configurations", body = PaginatedResponse<TrackSummary>),
        (status = 400, description = "Invalid pagination", body = ErrorResponse)
    )
)]
pub(crate) async fn list_tracks(
    Query(query): Query<TrackQuery>,
    Query(pagination): Query<PaginationQuery>,
    State(state): State<ApiState>,
) -> Result<Json<PaginatedResponse<TrackSummary>>, ApiError> {
    let offset = pagination.offset()?;
    let mut tracks = Entity::find().name_or_id_contains(query.q.as_deref().unwrap_or(""));
    if let Some(location) = query.location {
        tracks = tracks.filter(
            lfsplanet_core::models::track::Column::Location
                .eq(location.trim().to_ascii_uppercase()),
        );
    }
    let total_items = tracks
        .clone()
        .count(&state.database)
        .await
        .map_err(ApiError::database)?;
    let tracks = tracks
        .in_catalogue_order()
        .offset(offset)
        .limit(pagination.per_page)
        .all(&state.database)
        .await
        .map_err(ApiError::database)?;
    let attachments = super::attachments::load(
        &state.database,
        tracks
            .iter()
            .flat_map(|track| [track.image_attachment_id, track.outline_attachment_id])
            .flatten()
            .collect::<Vec<_>>(),
    )
    .await?;
    let locations = TrackLocationSummary::load(&state.database).await?;
    Ok(Json(PaginatedResponse {
        items: tracks
            .into_iter()
            .map(|track| TrackSummary::from_record(track, &attachments, &locations))
            .collect::<Result<Vec<_>, _>>()?,
        pagination: pagination.metadata(total_items),
    }))
}
