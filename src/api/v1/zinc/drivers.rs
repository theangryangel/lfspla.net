//! ZINC driver profile and fastest-lap endpoints.

use axum::{
    Json,
    extract::{Query, State},
};
use lfsplanet_zinc::{
    models::{EntryStatus, PlayerZincStats, stats},
    safety::hundredths_to_f64,
};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

use super::{ZincFastestLap, ZincTrack, ZincVehicle};
use crate::api::{
    ApiError, ApiState, ErrorResponse, ListResponse, extractors as extract, v1::PlayerSummary,
};

/// How many recent races a driver's summary carries.
const RECENT_RACES: u64 = 10;

pub(super) fn router() -> OpenApiRouter<ApiState> {
    OpenApiRouter::new()
        .routes(routes!(list_fastest_laps))
        .routes(routes!(get_driver))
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
    /// Current safety rating (`0.00`-`4.99`, neutral `2.50`).
    safety_rating: f64,
}

/// Incidents in a driver's races, counted. Contact is counted against both
/// drivers: LFS doesn't say whose fault it was.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ZincIncidentCounts {
    yellow_flags: i64,
    blue_flags: i64,
    blue_flag_yields: i64,
    collisions: i64,
    object_hits: i64,
    penalties: i64,
    teleports_to_pits: i64,
}

/// One of a driver's races.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ZincDriverRace {
    race_id: i64,
    /// Curated circuit name (ZINC override if set, otherwise the base track's name).
    name: String,
    track: ZincTrack,
    #[schema(required)]
    layout: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    started_at: OffsetDateTime,
    vehicle: ZincVehicle,
    status: EntryStatus,
    #[schema(required)]
    finish_position: Option<i16>,
    points: i32,
    /// Safety rating change from this race.
    safety_delta: f64,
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

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct FastestLapQuery {
    /// Only laps on this track code.
    track: Option<String>,
}

#[utoipa::path(
    get, path = "/api/v1/zinc/fastest-laps", operation_id = "list_zinc_fastest_laps", tag = "zinc",
    params(FastestLapQuery),
    responses(
        (status = 200, description = "The fastest lap on each track, layout and vehicle", body = ListResponse<ZincFastestLap>),
        (status = 400, description = "Invalid track code", body = ErrorResponse)
    )
)]
pub(crate) async fn list_fastest_laps(
    Query(query): Query<FastestLapQuery>,
    State(state): State<ApiState>,
) -> Result<Json<ListResponse<ZincFastestLap>>, ApiError> {
    let track = query.track.as_deref().map(super::parse_track).transpose()?;
    let rows = stats::fastest_laps(&state.database, track).await?;
    let players = super::players(&state, rows.iter().map(|row| row.player_id)).await?;
    let items: Vec<_> = rows
        .into_iter()
        .filter_map(|row| ZincFastestLap::from_row(row, &players))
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
    let totals = player.zinc_standing(database).await?.map(|row| ZincTotals {
        position: row.position,
        points: row.points,
        races: row.races,
        wins: row.wins,
        podiums: row.podiums,
        best_finish: row.best_finish,
        safety_rating: hundredths_to_f64(row.safety_rating),
    });
    let incidents = player.zinc_incident_counts(database).await?;
    let recent_races = player
        .zinc_recent_races(database, RECENT_RACES)
        .await?
        .into_iter()
        .map(|row| ZincDriverRace {
            race_id: row.round_id,
            name: row.circuit_name,
            track: ZincTrack::new(&row.track_id, row.track_name),
            layout: row.layout,
            started_at: row.started_at,
            vehicle: ZincVehicle::new(&row.vehicle_id, row.vehicle_name),
            status: row.status,
            finish_position: row.finish_position,
            points: row.points,
            safety_delta: hundredths_to_f64(row.safety_delta),
            drivers: row.drivers,
        })
        .collect();
    Ok(Json(ZincDriverResponse {
        player: player.into(),
        totals,
        incidents: ZincIncidentCounts {
            yellow_flags: incidents.yellow_flags,
            blue_flags: incidents.blue_flags,
            blue_flag_yields: incidents.blue_flag_yields,
            collisions: incidents.collisions,
            object_hits: incidents.object_hits,
            penalties: incidents.penalties,
            teleports_to_pits: incidents.teleports_to_pits,
        },
        recent_races,
    }))
}
