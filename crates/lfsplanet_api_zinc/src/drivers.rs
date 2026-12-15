//! ZINC driver profile endpoint.

use axum::{Json, extract::State};
use lfsplanet_zinc::{
    models::{EntryStatus, PlayerZincStats, stats::IncidentCounts},
    safety::hundredths_to_f64,
};
use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use super::{ZincApiState, ZincTrack, ZincVehicle};
use lfsplanet_api_core::{ApiError, ErrorResponse, PlayerSummary, extractors as extract};

/// How many recent races a driver's summary carries.
const RECENT_RACES: u64 = 10;

pub(super) fn router() -> OpenApiRouter<ZincApiState> {
    OpenApiRouter::new().routes(routes!(get_driver))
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
    incidents: IncidentCounts,
    /// Newest first.
    recent_races: Vec<ZincDriverRace>,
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
    State(state): State<ZincApiState>,
) -> Result<Json<ZincDriverResponse>, ApiError> {
    let database = &state.database;
    let (standing, incidents, recent) = tokio::try_join!(
        player.zinc_standing(database),
        player.zinc_incident_counts(database),
        player.zinc_recent_races(database, RECENT_RACES),
    )?;
    let totals = standing.map(|row| ZincTotals {
        position: row.position,
        points: row.points,
        races: row.races,
        wins: row.wins,
        podiums: row.podiums,
        best_finish: row.best_finish,
        safety_rating: hundredths_to_f64(row.safety_rating),
    });
    let recent_races = recent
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
        incidents,
        recent_races,
    }))
}
