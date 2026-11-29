//! ZINC results: standings, races, fastest laps and each driver's record.
//!
//! Every race listed had results; ZINC writes nothing else. Standings rank by
//! points, then wins, then player id, as ZINC does in game.

use std::collections::HashMap;

use axum::{
    Json,
    extract::{Path, Query, State},
};
use lfsplanet_core::{models::player, track_id::TrackId};
use lfsplanet_zinc::{
    models::entry::EntryStatus,
    race_length::RaceLength,
    stats::{self, RaceFilter},
};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::api::{
    ApiError, ApiState, ErrorResponse, ListResponse, PaginatedResponse, PaginationQuery,
    extractors as extract, v1::PlayerSummary,
};

/// How many recent races a driver's summary carries.
const RECENT_RACES: u64 = 10;

pub(super) fn router() -> OpenApiRouter<ApiState> {
    OpenApiRouter::new()
        .routes(routes!(list_standings))
        .routes(routes!(list_races))
        .routes(routes!(get_race))
        .routes(routes!(list_fastest_laps))
        .routes(routes!(get_driver))
}

/// A track, by code and name.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct ZincTrack {
    code: String,
    name: String,
}

/// A car, by code and name.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct ZincVehicle {
    code: String,
    name: String,
}

/// How long a race ran.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RaceLengthKind {
    Untimed,
    Practice,
    Laps,
    Hours,
}

/// A race's length: a kind, and the count of laps or hours.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
pub(crate) struct ZincRaceLength {
    kind: RaceLengthKind,
    #[schema(required)]
    count: Option<u32>,
}

impl From<RaceLength> for ZincRaceLength {
    fn from(length: RaceLength) -> Self {
        let (kind, count) = match length {
            RaceLength::Untimed => (RaceLengthKind::Untimed, None),
            RaceLength::Practice => (RaceLengthKind::Practice, None),
            RaceLength::Laps(laps) => (RaceLengthKind::Laps, Some(laps.into())),
            RaceLength::Hours(hours) => (RaceLengthKind::Hours, Some(hours.into())),
        };
        Self { kind, count }
    }
}

/// How a driver's race went.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ZincEntryStatus {
    Finished,
    /// Retired, or still out there when the race ended.
    Dnf,
}

impl From<EntryStatus> for ZincEntryStatus {
    fn from(status: EntryStatus) -> Self {
        match status {
            EntryStatus::Finished => Self::Finished,
            EntryStatus::Dnf => Self::Dnf,
        }
    }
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
}

/// A driver's totals, without the player.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ZincTotals {
    /// From 1.
    position: i64,
    points: i64,
    races: i64,
    wins: i64,
    podiums: i64,
    #[schema(required)]
    best_finish: Option<i16>,
}

/// Incidents in a driver's races, counted. Contact is counted against both
/// drivers: LFS doesn't say whose fault it was.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ZincIncidentCounts {
    yellow_flags: i64,
    blue_flags: i64,
    collisions: i64,
    object_hits: i64,
    penalties: i64,
    teleports_to_pits: i64,
}

/// The winner of a race, and their car.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ZincWinner {
    player: PlayerSummary,
    vehicle: ZincVehicle,
}

/// A race, as listed.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ZincRaceSummary {
    id: i64,
    track: ZincTrack,
    /// A layout loaded on the track, if any.
    #[schema(required)]
    layout: Option<String>,
    /// Absent only if the stored length is unreadable.
    #[schema(required)]
    length: Option<ZincRaceLength>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    started_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    ended_at: OffsetDateTime,
    drivers: i64,
    #[schema(required)]
    winner: Option<ZincWinner>,
}

/// One driver's result in a race.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ZincRaceResult {
    player: PlayerSummary,
    vehicle: ZincVehicle,
    status: ZincEntryStatus,
    /// Classified position, from 1.
    #[schema(required)]
    finish_position: Option<i16>,
    /// Grid slot, from 1.
    #[schema(required)]
    grid_position: Option<i16>,
    #[schema(required)]
    race_time_ms: Option<i64>,
    /// Their fastest completed lap: a race lap as LFS timed it, not
    /// validated like a hotlap.
    #[schema(required)]
    best_lap_ms: Option<i64>,
    /// Which lap it was, from 1.
    #[schema(required)]
    best_lap_number: Option<i16>,
    laps_done: i32,
    pit_stops: i32,
    points: i32,
}

/// A race and its results.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ZincRaceResponse {
    race: ZincRaceSummary,
    /// Classified drivers in order, then the rest by laps done.
    results: Vec<ZincRaceResult>,
}

/// One of a driver's races.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ZincDriverRace {
    race_id: i64,
    track: ZincTrack,
    #[schema(required)]
    layout: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    started_at: OffsetDateTime,
    vehicle: ZincVehicle,
    status: ZincEntryStatus,
    #[schema(required)]
    finish_position: Option<i16>,
    points: i32,
    drivers: i64,
}

/// A driver's ZINC record.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ZincDriverResponse {
    player: PlayerSummary,
    /// Absent until they've raced.
    #[schema(required)]
    totals: Option<ZincTotals>,
    incidents: ZincIncidentCounts,
    /// Newest first.
    recent_races: Vec<ZincDriverRace>,
}

/// The fastest lap on one track, layout and car.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ZincFastestLap {
    track: ZincTrack,
    #[schema(required)]
    layout: Option<String>,
    vehicle: ZincVehicle,
    /// A race lap as LFS timed it, not validated like a hotlap.
    best_lap_ms: i64,
    player: PlayerSummary,
    race_id: i64,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    set_at: OffsetDateTime,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct RaceQuery {
    /// Only races on this track code.
    track: Option<String>,
    /// Only races this LFS username drove in.
    player: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct FastestLapQuery {
    /// Only laps on this track code.
    track: Option<String>,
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
    State(state): State<ApiState>,
) -> Result<Json<PaginatedResponse<ZincStanding>>, ApiError> {
    let offset = pagination.offset()?;
    let (rows, total) = stats::standings(&state.database, pagination.per_page, offset)
        .await
        .map_err(ApiError::database)?;
    let mut players = players(&state, rows.iter().map(|row| row.player_id)).await?;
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
            })
        })
        .collect();
    Ok(Json(PaginatedResponse {
        items,
        pagination: pagination.metadata(total),
    }))
}

#[utoipa::path(
    get, path = "/api/v1/zinc/races", operation_id = "list_zinc_races", tag = "zinc",
    params(RaceQuery, PaginationQuery),
    responses(
        (status = 200, description = "Races newest first", body = PaginatedResponse<ZincRaceSummary>),
        (status = 400, description = "Invalid track code or pagination", body = ErrorResponse)
    )
)]
pub(crate) async fn list_races(
    Query(query): Query<RaceQuery>,
    Query(pagination): Query<PaginationQuery>,
    State(state): State<ApiState>,
) -> Result<Json<PaginatedResponse<ZincRaceSummary>>, ApiError> {
    let offset = pagination.offset()?;
    let player_id = match query.player.as_deref() {
        Some(username) => match player::Model::find_by_username(&state.database, username)
            .await
            .map_err(ApiError::database)?
        {
            Some(player) => Some(player.id),
            // Nobody by that name has raced.
            None => {
                return Ok(Json(PaginatedResponse {
                    items: Vec::new(),
                    pagination: pagination.metadata(0),
                }));
            }
        },
        None => None,
    };
    let filter = RaceFilter {
        track: query.track.as_deref().map(parse_track).transpose()?,
        player_id,
    };
    let (rows, total) = stats::races(&state.database, &filter, pagination.per_page, offset)
        .await
        .map_err(ApiError::database)?;
    let items = race_summaries(&state, rows).await?;
    Ok(Json(PaginatedResponse {
        items,
        pagination: pagination.metadata(total),
    }))
}

#[utoipa::path(
    get, path = "/api/v1/zinc/races/{race}", operation_id = "get_zinc_race", tag = "zinc",
    params(("race" = i64, Path, description = "Race id")),
    responses(
        (status = 200, description = "The race and its results", body = ZincRaceResponse),
        (status = 404, description = "Race not found", body = ErrorResponse)
    )
)]
pub(crate) async fn get_race(
    Path(id): Path<i64>,
    State(state): State<ApiState>,
) -> Result<Json<ZincRaceResponse>, ApiError> {
    let race = stats::race(&state.database, id)
        .await
        .map_err(ApiError::database)?
        .ok_or_else(|| ApiError::not_found("race_not_found", "Race"))?;
    let results = stats::results(&state.database, id)
        .await
        .map_err(ApiError::database)?;
    let mut players = players(&state, results.iter().map(|row| row.player_id)).await?;
    let race = race_summaries(&state, vec![race])
        .await?
        .pop()
        .ok_or_else(|| ApiError::not_found("race_not_found", "Race"))?;
    let results = results
        .into_iter()
        .filter_map(|row| {
            Some(ZincRaceResult {
                player: players.remove(&row.player_id)?,
                vehicle: ZincVehicle {
                    code: row.vehicle_id.to_string(),
                    name: row.vehicle_name,
                },
                status: row.status.into(),
                finish_position: row.finish_position,
                grid_position: row.grid_position,
                race_time_ms: row.race_time_ms,
                best_lap_ms: row.best_lap_ms,
                best_lap_number: row.best_lap_number,
                laps_done: row.laps_done,
                pit_stops: row.pit_stops,
                points: row.points,
            })
        })
        .collect();
    Ok(Json(ZincRaceResponse { race, results }))
}

#[utoipa::path(
    get, path = "/api/v1/zinc/fastest-laps", operation_id = "list_zinc_fastest_laps", tag = "zinc",
    params(FastestLapQuery),
    responses(
        (status = 200, description = "The fastest lap on each track, layout and car", body = ListResponse<ZincFastestLap>),
        (status = 400, description = "Invalid track code", body = ErrorResponse)
    )
)]
pub(crate) async fn list_fastest_laps(
    Query(query): Query<FastestLapQuery>,
    State(state): State<ApiState>,
) -> Result<Json<ListResponse<ZincFastestLap>>, ApiError> {
    let track = query.track.as_deref().map(parse_track).transpose()?;
    let rows = stats::fastest_laps(&state.database, track)
        .await
        .map_err(ApiError::database)?;
    // One driver can hold several laps, so each is cloned.
    let players = players(&state, rows.iter().map(|row| row.player_id)).await?;
    let items: Vec<_> = rows
        .into_iter()
        .filter_map(|row| {
            Some(ZincFastestLap {
                player: players.get(&row.player_id)?.clone(),
                track: ZincTrack {
                    code: row.track_id.to_string(),
                    name: row.track_name,
                },
                layout: row.layout,
                vehicle: ZincVehicle {
                    code: row.vehicle_id.to_string(),
                    name: row.vehicle_name,
                },
                best_lap_ms: row.best_lap_ms,
                race_id: row.round_id,
                set_at: row.set_at,
            })
        })
        .collect();
    Ok(Json(items.into()))
}

#[utoipa::path(
    get, path = "/api/v1/players/{lfs_username}/zinc", operation_id = "get_zinc_driver", tag = "zinc",
    params(("lfs_username" = String, Path, description = "Stable LFS account name")),
    responses(
        (status = 200, description = "The driver's ZINC record; totals are absent until they've raced", body = ZincDriverResponse),
        (status = 404, description = "Player not found", body = ErrorResponse)
    )
)]
pub(crate) async fn get_driver(
    extract::Player(player): extract::Player,
    State(state): State<ApiState>,
) -> Result<Json<ZincDriverResponse>, ApiError> {
    let database = &state.database;
    let totals = stats::standing(database, player.id)
        .await
        .map_err(ApiError::database)?
        .map(|row| ZincTotals {
            position: row.position,
            points: row.points,
            races: row.races,
            wins: row.wins,
            podiums: row.podiums,
            best_finish: row.best_finish,
        });
    let incidents = stats::incident_counts(database, player.id)
        .await
        .map_err(ApiError::database)?;
    let recent_races = stats::driver_races(database, player.id, RECENT_RACES)
        .await
        .map_err(ApiError::database)?
        .into_iter()
        .map(|row| ZincDriverRace {
            race_id: row.round_id,
            track: ZincTrack {
                code: row.track_id.to_string(),
                name: row.track_name,
            },
            layout: row.layout,
            started_at: row.started_at,
            vehicle: ZincVehicle {
                code: row.vehicle_id.to_string(),
                name: row.vehicle_name,
            },
            status: row.status.into(),
            finish_position: row.finish_position,
            points: row.points,
            drivers: row.drivers,
        })
        .collect();
    Ok(Json(ZincDriverResponse {
        player: player.into(),
        totals,
        incidents: ZincIncidentCounts {
            yellow_flags: incidents.yellow_flags,
            blue_flags: incidents.blue_flags,
            collisions: incidents.collisions,
            object_hits: incidents.object_hits,
            penalties: incidents.penalties,
            teleports_to_pits: incidents.teleports_to_pits,
        },
        recent_races,
    }))
}

/// Summaries for `rows`, with their winners.
async fn race_summaries(
    state: &ApiState,
    rows: Vec<stats::RaceSummary>,
) -> Result<Vec<ZincRaceSummary>, ApiError> {
    let players = players(state, rows.iter().filter_map(|row| row.winner_id)).await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let length = row.race_length().map(Into::into);
            let winner = match (
                row.winner_id,
                row.winner_vehicle_id,
                row.winner_vehicle_name,
            ) {
                (Some(id), Some(vehicle), Some(name)) => {
                    players.get(&id).cloned().map(|player| ZincWinner {
                        player,
                        vehicle: ZincVehicle {
                            code: vehicle.to_string(),
                            name,
                        },
                    })
                }
                _ => None,
            };
            ZincRaceSummary {
                id: row.id,
                track: ZincTrack {
                    code: row.track_id.to_string(),
                    name: row.track_name,
                },
                layout: row.layout,
                length,
                started_at: row.started_at,
                ended_at: row.ended_at,
                drivers: row.drivers,
                winner,
            }
        })
        .collect())
}

/// Player summaries by id.
async fn players(
    state: &ApiState,
    ids: impl IntoIterator<Item = i64>,
) -> Result<HashMap<i64, PlayerSummary>, ApiError> {
    let ids: Vec<i64> = ids.into_iter().collect();
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    Ok(player::Entity::find()
        .filter(player::Column::Id.is_in(ids))
        .all(&state.database)
        .await
        .map_err(ApiError::database)?
        .into_iter()
        .map(|player| (player.id, player.into()))
        .collect())
}

fn parse_track(code: &str) -> Result<TrackId, ApiError> {
    code.parse::<insim_core::track::Track>()
        .map(TrackId)
        .map_err(|_| {
            ApiError::new(
                axum::http::StatusCode::BAD_REQUEST,
                "invalid_track",
                "Use a track code such as BL1 or AS1X",
            )
        })
}

#[cfg(test)]
mod tests;
