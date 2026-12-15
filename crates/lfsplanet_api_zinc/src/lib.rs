//! ZINC results: standings, races, drivers, and catalogue.
//!
//! Every race listed had results; ZINC writes nothing else. Standings rank by
//! points, then wins, then player id, as ZINC does in game.

mod catalogue;
mod drivers;
mod races;
mod standings;

use std::collections::{HashMap, HashSet};

use axum::extract::FromRef;
use lfsplanet_api_core::{
    ApiError, PlayerSummary, TrackLocationSummary, TrackSummary, attachments,
};
use lfsplanet_core::{
    milliseconds::Milliseconds,
    models::{player, track as core_track},
    track_id::TrackId,
};
use lfsplanet_zinc::{models::stats, race_length::RaceLength};
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};
use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;

/// Dependencies required by ZINC HTTP endpoints.
#[derive(Clone)]
pub struct ZincApiState {
    pub database: DatabaseConnection,
}

impl FromRef<ZincApiState> for DatabaseConnection {
    fn from_ref(state: &ZincApiState) -> Self {
        state.database.clone()
    }
}

fn openapi_router() -> OpenApiRouter<ZincApiState> {
    OpenApiRouter::new()
        .merge(standings::router())
        .merge(races::router())
        .merge(drivers::router())
        .merge(catalogue::router())
}

/// Generates the OpenAPI paths and schemas for ZINC endpoints without requiring runtime state.
pub fn openapi() -> utoipa::openapi::OpenApi {
    openapi_router().split_for_parts().1
}

/// Builds the concrete ZINC HTTP router wired to `state`.
pub fn router(state: ZincApiState) -> axum::Router {
    openapi_router().split_for_parts().0.with_state(state)
}

/// A track, by code and name.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct ZincTrack {
    code: String,
    name: String,
}

impl ZincTrack {
    fn new(code: &impl ToString, name: String) -> Self {
        Self {
            code: code.to_string(),
            name,
        }
    }
}

/// A vehicle, by code and name.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct ZincVehicle {
    code: String,
    name: String,
}

impl ZincVehicle {
    fn new(code: &impl ToString, name: String) -> Self {
        Self {
            code: code.to_string(),
            name,
        }
    }
}

/// A curated circuit in ZINC's rotation (base LFS track plus optional layout).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct ZincCircuit {
    /// Seeded ZINC circuit slug when known, if any.
    #[schema(required)]
    id: Option<String>,
    /// Curated circuit name (ZINC override if set, otherwise the base track's name).
    name: String,
    /// Base Live for Speed track configuration with imagery and location.
    track: TrackSummary,
    /// Autocross layout name loaded on the track, if any.
    #[schema(required)]
    layout: Option<String>,
    /// Layout/circuit author attribution, if any.
    #[schema(required)]
    author: Option<String>,
}

/// The fastest lap on one track, layout and ZINC vehicle. A track with a layout
/// is a different track.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct ZincFastestLap {
    track: ZincTrack,
    #[schema(required)]
    layout: Option<String>,
    /// ZINC ladder variant slug (e.g. `fxo3`), if matched against the ladder.
    #[schema(required)]
    zinc_vehicle_id: Option<String>,
    vehicle: ZincVehicle,
    /// A race lap as LFS timed it, not validated like a hotlap.
    best_lap_ms: Milliseconds,
    player: PlayerSummary,
    race_id: i64,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    set_at: OffsetDateTime,
}

impl ZincFastestLap {
    fn from_row(row: stats::FastestLap, players: &HashMap<i64, PlayerSummary>) -> Option<Self> {
        Some(Self {
            player: players.get(&row.player_id)?.clone(),
            track: ZincTrack::new(&row.track_id, row.track_name),
            layout: row.layout,
            zinc_vehicle_id: row.zinc_vehicle_id,
            vehicle: ZincVehicle::new(&row.vehicle_id, row.vehicle_name),
            best_lap_ms: row.best_lap_ms,
            race_id: row.round_id,
            set_at: row.set_at,
        })
    }
}

/// How long a race ran.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RaceLengthKind {
    Laps,
    Hours,
}

/// A race's length: a kind, and the count of laps or hours.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
pub(crate) struct ZincRaceLength {
    kind: RaceLengthKind,
    count: u32,
}

impl From<RaceLength> for ZincRaceLength {
    fn from(length: RaceLength) -> Self {
        let (kind, count) = match length {
            RaceLength::Laps(laps) => (RaceLengthKind::Laps, laps.into()),
            RaceLength::Hours(hours) => (RaceLengthKind::Hours, hours.into()),
        };
        Self { kind, count }
    }
}

/// Player summaries by id.
async fn players(
    state: &ZincApiState,
    ids: impl IntoIterator<Item = i64>,
) -> Result<HashMap<i64, PlayerSummary>, ApiError> {
    let ids: Vec<i64> = ids
        .into_iter()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    Ok(player::Entity::find()
        .filter(player::Column::Id.is_in(ids))
        .all(&state.database)
        .await?
        .into_iter()
        .map(|player| (player.id, player.into()))
        .collect())
}

/// Batch-load [`TrackSummary`] records (with attachments and locations) by track id.
async fn load_track_summaries(
    state: &ZincApiState,
    ids: impl IntoIterator<Item = TrackId>,
) -> Result<HashMap<TrackId, TrackSummary>, ApiError> {
    let ids: Vec<TrackId> = ids
        .into_iter()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let core_tracks: Vec<core_track::Model> = core_track::Entity::find()
        .filter(core_track::Column::Id.is_in(ids))
        .all(&state.database)
        .await?;
    let attachment_ids: Vec<i64> = core_tracks
        .iter()
        .flat_map(|t| [t.image_attachment_id, t.outline_attachment_id])
        .flatten()
        .collect();
    let track_attachments = attachments::load(&state.database, attachment_ids).await?;
    let locations = TrackLocationSummary::load(&state.database).await?;
    let mut summaries = HashMap::with_capacity(core_tracks.len());
    for track in core_tracks {
        let id = track.id;
        summaries.insert(
            id,
            TrackSummary::from_record(track, &track_attachments, &locations)?,
        );
    }
    Ok(summaries)
}

fn parse_optional_track(code: Option<&str>) -> Result<Option<TrackId>, ApiError> {
    let Some(code) = code.map(str::trim).filter(|code| !code.is_empty()) else {
        return Ok(None);
    };
    code.to_ascii_uppercase()
        .parse::<insim_core::track::Track>()
        .map(|track| Some(TrackId(track)))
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
