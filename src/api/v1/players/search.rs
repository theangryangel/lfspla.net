//! Public player search.

use crate::api::{
    ApiError, ApiState, ErrorResponse, PaginatedResponse, PaginationQuery, v1::PlayerSummary,
};
use axum::{
    Json,
    extract::{Query, State},
};
use lfsplanet_core::models::player::{
    Column as PlayerColumn, Entity as PlayerEntity, PlayerFilter,
};
use sea_orm::sea_query::{Expr, Func};
use sea_orm::{
    ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder, QuerySelect, QueryTrait,
};
use serde::Deserialize;
use utoipa::IntoParams;

/// Search text for the public driver finder.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct PlayerSearchQuery {
    /// Username or display name search text.
    q: Option<String>,
    /// ISO alpha-2 country code; matches the ranking country, not a display flag.
    #[param(value_type = Option<String>)]
    country: Option<lfsplanet_core::country::CountryCode>,
    /// Whether the player authors an available vehicle mod.
    vehicle_author: Option<bool>,
}

#[utoipa::path(
    get,
    path = "/api/v1/players",
    tag = "players",
    params(PlayerSearchQuery, PaginationQuery),
    responses(
        (status = 200, description = "Drivers in username order, optionally filtered by name and country", body = PaginatedResponse<PlayerSummary>),
        (status = 400, description = "Invalid country or pagination", body = ErrorResponse)
    )
)]
pub(crate) async fn search(
    Query(query): Query<PlayerSearchQuery>,
    Query(pagination): Query<PaginationQuery>,
    State(state): State<ApiState>,
) -> Result<Json<PaginatedResponse<PlayerSummary>>, ApiError> {
    let offset = pagination.offset()?;
    let mut players = PlayerEntity::find();
    if let Some(query) = query.q.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
        players = players.matching(query);
    }
    if let Some(country) = query.country {
        players = players.filter(PlayerColumn::CountryCode.eq(country));
    }
    if let Some(vehicle_author) = query.vehicle_author {
        use lfsplanet_core::models::vehicle;
        let authors = vehicle::Entity::find()
            .select_only()
            .column(vehicle::Column::AuthorPlayerId)
            .filter(vehicle::Column::AuthorPlayerId.is_not_null())
            .filter(vehicle::Column::Available.eq(true))
            .filter(vehicle::Column::Kind.eq("mod"))
            .into_query();
        players = players.filter(if vehicle_author {
            PlayerColumn::Id.in_subquery(authors)
        } else {
            PlayerColumn::Id.not_in_subquery(authors)
        });
    }
    let total_items = players
        .clone()
        .count(&state.database)
        .await
        .map_err(ApiError::database)?;
    if pagination.per_page == 0 {
        return Ok(Json(pagination.response(Vec::new(), total_items)));
    }
    let matches = players
        .order_by_asc(Func::lower(Expr::col(PlayerColumn::LfsUsername)))
        .order_by_asc(PlayerColumn::Id)
        .offset(offset)
        .limit(pagination.per_page)
        .all(&state.database)
        .await
        .map_err(ApiError::database)?;

    Ok(Json(PaginatedResponse {
        items: matches.into_iter().map(PlayerSummary::from).collect(),
        pagination: pagination.metadata(total_items),
    }))
}
