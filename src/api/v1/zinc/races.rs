//! ZINC race listing, race detail, and narrative report endpoints.

use std::collections::HashMap;

use axum::{
    Json,
    extract::{Path, Query, State},
};
use lfsplanet_core::{milliseconds::Milliseconds, models::player};
use lfsplanet_zinc::{
    models::{
        EntryStatus,
        stats::{self, RaceFilter},
    },
    narrative::RaceMomentKind,
    safety::{SafetyMode, hundredths_to_f64},
};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

use super::{ZincCircuit, ZincRaceLength, ZincVehicle};
use crate::api::{
    ApiError, ApiState, ErrorResponse, PaginatedResponse, PaginationQuery, v1::PlayerSummary,
};

pub(super) fn router() -> OpenApiRouter<ApiState> {
    OpenApiRouter::new()
        .routes(routes!(list_races))
        .routes(routes!(get_race))
}

/// The winner of a race, and their vehicle.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ZincWinner {
    player: PlayerSummary,
    vehicle: ZincVehicle,
}

/// A race, as listed.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ZincRaceSummary {
    id: i64,
    /// The ZINC combo this race ran under, if any.
    #[schema(required)]
    combo_id: Option<String>,
    circuit: ZincCircuit,
    /// Absent only if the stored length is unreadable.
    #[schema(required)]
    length: Option<ZincRaceLength>,
    safety_mode: SafetyMode,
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
    /// ZINC ladder variant slug (e.g. `fxo3`), if matched against the combo.
    #[schema(required)]
    zinc_vehicle_id: Option<String>,
    /// Per-combo class label (e.g. `Class A`), if the race was multi-class.
    #[schema(required)]
    class: Option<String>,
    /// Classified finishing position within `class` (from 1), if applicable.
    #[schema(required)]
    class_position: Option<i16>,
    status: EntryStatus,
    /// Classified position, from 1.
    #[schema(required)]
    finish_position: Option<i16>,
    /// Grid slot, from 1.
    #[schema(required)]
    grid_position: Option<i16>,
    #[schema(required)]
    race_time_ms: Option<Milliseconds>,
    /// Their fastest completed lap: a race lap as LFS timed it, not
    /// validated like a hotlap.
    #[schema(required)]
    best_lap_ms: Option<Milliseconds>,
    /// Which lap it was, from 1.
    #[schema(required)]
    best_lap_number: Option<i16>,
    laps_done: i32,
    pit_stops: i32,
    points: i32,
    /// Safety rating change from this race (e.g. `+0.18` or `-0.25`).
    safety_delta: f64,
    /// Clamped safety rating after this race (`0.00`-`4.99`).
    safety_rating_after: f64,
}

/// One notable moment in a race report.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ZincRaceMoment {
    /// Lap number (from 1), if applicable.
    #[schema(required)]
    lap: Option<i32>,
    kind: RaceMomentKind,
    text: String,
}

/// Server-generated summary and key moments for a race.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ZincRaceReport {
    summary: String,
    moments: Vec<ZincRaceMoment>,
}

/// A race and its results.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ZincRaceResponse {
    race: ZincRaceSummary,
    /// Classified drivers in order, then the rest by laps done.
    results: Vec<ZincRaceResult>,
    /// Server-generated race report and chronological key moments.
    report: ZincRaceReport,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct RaceQuery {
    /// Only races on this track code.
    track: Option<String>,
    /// Only races this LFS username drove in.
    player: Option<String>,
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
        Some(username) => match player::Model::find_by_username(&state.database, username).await? {
            Some(player) => Some(player.id),
            None => return Ok(Json(pagination.response(Vec::new(), 0))),
        },
        None => None,
    };
    let filter = RaceFilter {
        track: query.track.as_deref().map(super::parse_track).transpose()?,
        player_id,
    };
    let (rows, total) = stats::races(&state.database, &filter, pagination.per_page, offset).await?;
    let items = race_summaries(&state, rows).await?;
    Ok(Json(pagination.response(items, total)))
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
        .await?
        .ok_or_else(|| ApiError::not_found("race_not_found", "Race"))?;
    let results = stats::results(&state.database, id).await?;
    let incidents = stats::race_incidents(&state.database, id).await?;
    let player_ids = results
        .iter()
        .map(|row| row.player_id)
        .chain(incidents.iter().map(|inc| inc.player_id))
        .chain(incidents.iter().filter_map(|inc| inc.other_player_id));
    let mut players = super::players(&state, player_ids).await?;
    let names: HashMap<i64, String> = players
        .iter()
        .map(|(&id, p)| (id, p.display_name.clone()))
        .collect();
    let generated = lfsplanet_zinc::narrative::build_race_report(&results, &incidents, &names);
    let report = ZincRaceReport {
        summary: generated.summary,
        moments: generated
            .moments
            .into_iter()
            .map(|m| ZincRaceMoment {
                lap: m.lap,
                kind: m.kind,
                text: m.text,
            })
            .collect(),
    };
    let race = race_summaries(&state, vec![race])
        .await?
        .pop()
        .ok_or_else(|| ApiError::not_found("race_not_found", "Race"))?;
    let results = results
        .into_iter()
        .filter_map(|row| {
            Some(ZincRaceResult {
                player: players.remove(&row.player_id)?,
                vehicle: ZincVehicle::new(&row.vehicle_id, row.vehicle_name),
                zinc_vehicle_id: row.zinc_vehicle_id,
                class: row.class,
                class_position: row.class_position,
                status: row.status,
                finish_position: row.finish_position,
                grid_position: row.grid_position,
                race_time_ms: row.race_time_ms,
                best_lap_ms: row.best_lap_ms,
                best_lap_number: row.best_lap_number,
                laps_done: row.laps_done,
                pit_stops: row.pit_stops,
                points: row.points,
                safety_delta: hundredths_to_f64(row.safety_delta),
                safety_rating_after: hundredths_to_f64(row.safety_after),
            })
        })
        .collect();
    Ok(Json(ZincRaceResponse {
        race,
        results,
        report,
    }))
}

/// Summaries for `rows`, with their winners and track metadata.
async fn race_summaries(
    state: &ApiState,
    rows: Vec<stats::RaceSummary>,
) -> Result<Vec<ZincRaceSummary>, ApiError> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let players = super::players(state, rows.iter().filter_map(|row| row.winner_id)).await?;
    let track_summaries =
        super::load_track_summaries(state, rows.iter().map(|row| row.track_id)).await?;

    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let track = track_summaries.get(&row.track_id)?.clone();
            let length = row.race_length().map(Into::into);
            let winner = match (
                row.winner_id,
                row.winner_vehicle_id,
                row.winner_vehicle_name,
            ) {
                (Some(id), Some(vehicle), Some(name)) => {
                    players.get(&id).cloned().map(|player| ZincWinner {
                        player,
                        vehicle: ZincVehicle::new(&vehicle, name),
                    })
                }
                _ => None,
            };
            Some(ZincRaceSummary {
                id: row.id,
                combo_id: row.combo_id,
                circuit: ZincCircuit {
                    id: row.circuit_id,
                    name: row.circuit_name,
                    track,
                    layout: row.layout,
                },
                length,
                safety_mode: row.safety_mode,
                started_at: row.started_at,
                ended_at: row.ended_at,
                drivers: row.drivers,
                winner,
            })
        })
        .collect())
}
