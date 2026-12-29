//! Era capability endpoints.

use lfsplanet_hotlaps::era_slug::EraSlug;

mod charts;
mod combinations;
mod rankings;
pub mod response;
mod stats;
pub(crate) mod tracks;
mod upload;
pub(crate) mod vehicles;
mod world_records;

use crate::{ApiError, ErrorResponse, HotlapsApiState, ListResponse, extractors as extract};
use axum::{Json, extract::State};
use lfsplanet_hotlaps::models::{era, ranking as ranking_store, ranking::RankingFilter};
use rankings::RankingSummary;
use sea_orm::{EntityTrait, QueryOrder};
use serde::Serialize;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

/// An era and the rankings it offers.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct EraSummary {
    id: EraSlug,
    title: String,
    description: Option<String>,
    open: bool,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime, required)]
    opens_at: Option<time::OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime, required)]
    closes_at: Option<time::OffsetDateTime>,
    version_requirement: String,
    has_drag: bool,
    rankings: Vec<RankingSummary>,
}

/// Builds era routes.
pub(super) fn router(max_spr_upload_bytes: usize) -> OpenApiRouter<HotlapsApiState> {
    OpenApiRouter::new()
        .routes(routes!(list))
        .routes(routes!(detail))
        .merge(charts::router())
        .merge(combinations::router())
        .merge(rankings::router())
        .merge(stats::router())
        .merge(tracks::router())
        .merge(upload::router(max_spr_upload_bytes))
        .merge(vehicles::router())
        .routes(routes!(world_records::list))
        .routes(routes!(world_records::nations))
        .routes(routes!(world_records::teams))
}

#[utoipa::path(
    get,
    path = "/api/v1/eras",
    operation_id = "list_eras",
    tag = "eras",
    responses((status = 200, description = "Eras and the rankings they offer", body = ListResponse<EraSummary>))
)]
pub(crate) async fn list(
    State(state): State<HotlapsApiState>,
) -> Result<Json<ListResponse<EraSummary>>, ApiError> {
    // One statement: each era arrives already paired with the rankings it
    // offers. sea-orm prepends the era key ordering so it can group the rows,
    // which is the same chronological order the era list has always used, and
    // the ranking position survives as the final sort key.
    let (eras, drag_eras) = tokio::try_join!(
        era::Entity::find()
            .find_with_related(ranking_store::Entity)
            .order_by_asc(ranking_store::Column::Position)
            .all(&state.database),
        lfsplanet_hotlaps::models::Era::drag_era_ids(&state.database),
    )
    .map_err(ApiError::database)?;

    let now = time::OffsetDateTime::now_utc();
    Ok(Json(ListResponse::from(
        eras.into_iter()
            .map(|(era, rankings)| {
                let has_drag = drag_eras.contains(&era.id);
                era_summary(era, rankings, has_drag, now)
            })
            .collect::<Vec<_>>(),
    )))
}

#[utoipa::path(
    get,
    path = "/api/v1/eras/{era}",
    operation_id = "get_era",
    tag = "eras",
    params(("era" = String, Path, description = "Era slug")),
    responses(
        (status = 200, description = "One era and the rankings it offers", body = EraSummary),
        (status = 404, description = "Era was not found", body = ErrorResponse)
    )
)]
pub(crate) async fn detail(
    extract::Era(era): extract::Era,
    State(state): State<HotlapsApiState>,
) -> Result<Json<EraSummary>, ApiError> {
    let (rankings, drag_eras) = tokio::try_join!(
        ranking_store::Entity::find()
            .in_era(era.id)
            .order_by_asc(ranking_store::Column::Position)
            .all(&state.database),
        lfsplanet_hotlaps::models::Era::drag_era_ids(&state.database),
    )
    .map_err(ApiError::database)?;
    let has_drag = drag_eras.contains(&era.id);

    Ok(Json(era_summary(
        era,
        rankings,
        has_drag,
        time::OffsetDateTime::now_utc(),
    )))
}

/// Builds the era navigation payload shared by the list and detail endpoints.
fn era_summary(
    era: lfsplanet_hotlaps::models::Era,
    rankings: Vec<lfsplanet_hotlaps::models::Ranking>,
    has_drag: bool,
    now: time::OffsetDateTime,
) -> EraSummary {
    let open = era.is_open_at(now);
    EraSummary {
        id: era.slug,
        title: era.title,
        description: era.description,
        open,
        opens_at: era.opens_at,
        closes_at: era.closes_at,
        version_requirement: era.version_requirement.to_string(),
        has_drag,
        rankings: rankings.into_iter().map(Into::into).collect(),
    }
}
