//! ZINC standings endpoints: drivers, nations, and active teams.

use axum::{
    Json,
    extract::{Query, State},
};
use lfsplanet_zinc::{models::stats, safety::hundredths_to_f64};
use serde::Serialize;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::ZincApiState;
use lfsplanet_api_core::{
    ApiError, CodeNameSummary, ErrorResponse, PaginatedResponse, PaginationQuery, PlayerSummary,
    TeamSummary,
};

pub(super) fn router() -> OpenApiRouter<ZincApiState> {
    OpenApiRouter::new()
        .routes(routes!(list_standings))
        .routes(routes!(list_nation_standings))
        .routes(routes!(list_team_standings))
}

/// A driver's place in the standings.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ZincStanding {
    /// From 1.
    position: i64,
    player: PlayerSummary,
    points: i64,
    races: i64,
    wins: i64,
    podiums: i64,
    /// Their best finishing position, from 1, if they've ever been classified.
    #[schema(required)]
    best_finish: Option<i16>,
    /// Current safety rating (`0.00`-`4.99`, neutral `2.50`).
    safety_rating: f64,
}

/// A nation's place in the ZINC standings.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ZincNationStanding {
    /// From 1.
    position: i64,
    country: CodeNameSummary,
    points: i64,
    drivers: i64,
    races: i64,
    wins: i64,
    podiums: i64,
    /// Mean safety rating (`0.00`-`4.99`) across ranked drivers in this nation.
    avg_safety_rating: f64,
}

/// An active team's place in the ZINC standings.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ZincTeamStanding {
    /// From 1.
    position: i64,
    team: TeamSummary,
    points: i64,
    drivers: i64,
    races: i64,
    wins: i64,
    podiums: i64,
    /// Mean safety rating (`0.00`-`4.99`) across ranked drivers in this team.
    avg_safety_rating: f64,
}

#[utoipa::path(
    get, path = "/api/v1/zinc/standings", operation_id = "list_zinc_standings", tag = "zinc",
    params(PaginationQuery),
    responses(
        (status = 200, description = "Drivers by points, then wins, then player id", body = PaginatedResponse<ZincStanding>),
        (status = 400, description = "Invalid pagination", body = ErrorResponse)
    )
)]
pub(crate) async fn list_standings(
    Query(pagination): Query<PaginationQuery>,
    State(state): State<ZincApiState>,
) -> Result<Json<PaginatedResponse<ZincStanding>>, ApiError> {
    let offset = pagination.offset()?;
    let (rows, total) = stats::standings(&state.database, pagination.per_page, offset).await?;
    let mut players =
        PlayerSummary::load_by_ids(&state.database, rows.iter().map(|row| row.player_id)).await?;
    let items = rows
        .into_iter()
        .filter_map(|row| {
            Some(ZincStanding {
                player: players.remove(&row.player_id)?,
                position: row.position,
                points: row.points,
                races: row.races,
                wins: row.wins,
                podiums: row.podiums,
                best_finish: row.best_finish,
                safety_rating: hundredths_to_f64(row.safety_rating),
            })
        })
        .collect();
    Ok(Json(pagination.response(items, total)))
}

#[utoipa::path(
    get, path = "/api/v1/zinc/standings/nations", operation_id = "list_zinc_nation_standings", tag = "zinc",
    params(PaginationQuery),
    responses(
        (status = 200, description = "Nations by points, then wins, then drivers", body = PaginatedResponse<ZincNationStanding>),
        (status = 400, description = "Invalid pagination", body = ErrorResponse)
    )
)]
pub(crate) async fn list_nation_standings(
    Query(pagination): Query<PaginationQuery>,
    State(state): State<ZincApiState>,
) -> Result<Json<PaginatedResponse<ZincNationStanding>>, ApiError> {
    let offset = pagination.offset()?;
    let (rows, total) =
        stats::nation_standings(&state.database, pagination.per_page, offset).await?;
    let items = rows
        .into_iter()
        .map(|row| ZincNationStanding {
            position: row.position,
            country: CodeNameSummary::from_country_code(row.country_code),
            points: row.points,
            drivers: row.drivers,
            races: row.races,
            wins: row.wins,
            podiums: row.podiums,
            avg_safety_rating: hundredths_to_f64(row.avg_safety_rating),
        })
        .collect();
    Ok(Json(pagination.response(items, total)))
}

#[utoipa::path(
    get, path = "/api/v1/zinc/standings/teams", operation_id = "list_zinc_team_standings", tag = "zinc",
    params(PaginationQuery),
    responses(
        (status = 200, description = "Active teams by points, then wins, then drivers", body = PaginatedResponse<ZincTeamStanding>),
        (status = 400, description = "Invalid pagination", body = ErrorResponse)
    )
)]
pub(crate) async fn list_team_standings(
    Query(pagination): Query<PaginationQuery>,
    State(state): State<ZincApiState>,
) -> Result<Json<PaginatedResponse<ZincTeamStanding>>, ApiError> {
    let offset = pagination.offset()?;
    let (rows, total) = stats::team_standings(&state.database, pagination.per_page, offset).await?;
    let mut teams =
        TeamSummary::load_by_ids(&state.database, rows.iter().map(|row| row.team_id)).await?;
    let items = rows
        .into_iter()
        .filter_map(|row| {
            Some(ZincTeamStanding {
                position: row.position,
                team: teams.remove(&row.team_id)?,
                points: row.points,
                drivers: row.drivers,
                races: row.races,
                wins: row.wins,
                podiums: row.podiums,
                avg_safety_rating: hundredths_to_f64(row.avg_safety_rating),
            })
        })
        .collect();
    Ok(Json(pagination.response(items, total)))
}
