//! ZINC special events listing and detail endpoints.

use std::collections::{HashMap, HashSet};

use axum::{
    Json,
    extract::{Path, State},
};
use lfsplanet_api_core::{
    ApiError, ErrorResponse, ListResponse, PlayerSummary, TrackSummary, VehicleSummary,
};
use lfsplanet_core::milliseconds::Milliseconds;
use lfsplanet_zinc::{
    models::{
        EventConfig, IncidentKind, event as zinc_event, event_incident,
        stats::{self, EventStanding},
        track as zinc_track,
    },
    narrative::RaceMomentKind,
    safety::{CONTACT_HEAVY_MPS, CONTACT_LIGHT_MPS, CONTACT_MERGE_WINDOW},
};
use sea_orm::EntityTrait;
use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use super::{
    ZincApiState, ZincCircuit,
    catalogue::{self, ZincCatalogueVehicle},
};

pub(super) fn router() -> OpenApiRouter<ZincApiState> {
    OpenApiRouter::new()
        .routes(routes!(list_events))
        .routes(routes!(get_event))
}

/// Lifecycle state of a ZINC special event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ZincEventStatus {
    /// Seeded and announced, not yet started in-game.
    Upcoming,
    /// Currently running on the ZINC server.
    Live,
    /// Event window has concluded.
    Finished,
}

impl ZincEventStatus {
    fn from_model(event: &zinc_event::Model) -> Self {
        if event.finished_at.is_some() {
            Self::Finished
        } else if event.active {
            Self::Live
        } else if event.started_at.is_some() {
            Self::Finished
        } else {
            Self::Upcoming
        }
    }

    fn sort_rank(self) -> u8 {
        match self {
            Self::Live => 0,
            Self::Upcoming => 1,
            Self::Finished => 2,
        }
    }
}

/// One driver's aggregated standing in an endurance event.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct ZincEnduranceStanding {
    /// Overall position, from 1.
    position: i64,
    player: PlayerSummary,
    /// Most-used ZINC vehicle across the driver's completed laps.
    vehicle: ZincCatalogueVehicle,
    laps_done: i64,
    total_time_ms: Milliseconds,
    best_lap_ms: Milliseconds,
    /// 1-indexed lap number of `best_lap_ms` within the driver's event laps.
    best_lap_number: i64,
}

/// Fastest single lap recorded during an endurance event.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct ZincEnduranceFastestLap {
    player: PlayerSummary,
    vehicle: ZincCatalogueVehicle,
    best_lap_ms: Milliseconds,
    lap_number: i64,
}

/// Summary metadata for a drop-in endurance event.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct ZincEnduranceSummary {
    circuit: ZincCircuit,
    hours: u8,
    wind: u8,
    vehicles: Vec<ZincCatalogueVehicle>,
    drivers: i64,
    total_laps: i64,
    #[schema(required)]
    leader: Option<ZincEnduranceStanding>,
}

/// Aggregate incident counts across an endurance event.
#[derive(Debug, Clone, Default, Serialize, ToSchema)]
pub(crate) struct ZincEnduranceIncidentCounts {
    yellow_flags: i64,
    collisions: i64,
    object_hits: i64,
    penalties: i64,
}

/// One notable incident recorded during an endurance event.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct ZincEnduranceIncident {
    kind: RaceMomentKind,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    occurred_at: OffsetDateTime,
    text: String,
}

/// Full metadata and standings for a drop-in endurance event.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct ZincEnduranceDetails {
    circuit: ZincCircuit,
    hours: u8,
    wind: u8,
    vehicles: Vec<ZincCatalogueVehicle>,
    drivers: i64,
    total_laps: i64,
    #[schema(required)]
    fastest_lap: Option<ZincEnduranceFastestLap>,
    standings: Vec<ZincEnduranceStanding>,
    incidents: ZincEnduranceIncidentCounts,
    recent_incidents: Vec<ZincEnduranceIncident>,
}

/// Format-specific summary payload, tagged by `format`.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(tag = "format", rename_all = "snake_case")]
pub(crate) enum ZincEventSummaryDetails {
    Endurance(ZincEnduranceSummary),
}

/// Format-specific detail payload, tagged by `format`.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(tag = "format", rename_all = "snake_case")]
pub(crate) enum ZincEventDetails {
    Endurance(ZincEnduranceDetails),
}

/// A special event, as listed on `/zinc/events`.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct ZincEventSummary {
    id: String,
    name: String,
    status: ZincEventStatus,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime, required)]
    scheduled_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime, required)]
    started_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime, required)]
    ends_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime, required)]
    finished_at: Option<OffsetDateTime>,
    details: ZincEventSummaryDetails,
}

/// A special event and its format-specific details and standings.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct ZincEventResponse {
    id: String,
    name: String,
    status: ZincEventStatus,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime, required)]
    scheduled_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime, required)]
    started_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime, required)]
    ends_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime, required)]
    finished_at: Option<OffsetDateTime>,
    details: ZincEventDetails,
}

#[utoipa::path(
    get,
    path = "/api/v1/zinc/events",
    operation_id = "list_zinc_events",
    tag = "zinc",
    responses(
        (status = 200, description = "ZINC special events, live first, then upcoming, then finished", body = ListResponse<ZincEventSummary>)
    )
)]
pub(crate) async fn list_events(
    State(state): State<ZincApiState>,
) -> Result<Json<ListResponse<ZincEventSummary>>, ApiError> {
    let mut rows = zinc_event::Model::list_all(&state.database).await?;
    rows.sort_by(|a, b| {
        let sa = ZincEventStatus::from_model(a);
        let sb = ZincEventStatus::from_model(b);
        sa.sort_rank()
            .cmp(&sb.sort_rank())
            .then_with(|| match sa {
                ZincEventStatus::Upcoming => match (a.scheduled_at, b.scheduled_at) {
                    (Some(ta), Some(tb)) => ta.cmp(&tb),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => std::cmp::Ordering::Equal,
                },
                ZincEventStatus::Finished => {
                    let ta = a.finished_at.or(a.started_at);
                    let tb = b.finished_at.or(b.started_at);
                    tb.cmp(&ta)
                }
                ZincEventStatus::Live => a.started_at.cmp(&b.started_at),
            })
            .then_with(|| a.id.cmp(&b.id))
    });

    let mut items = Vec::with_capacity(rows.len());
    for event in rows {
        let Ok(config) = event.parsed_config() else {
            continue;
        };
        let Some(details) = hydrate_summary_details(&state, &event.id, &config).await? else {
            continue;
        };
        items.push(ZincEventSummary {
            status: ZincEventStatus::from_model(&event),
            id: event.id,
            name: event.name,
            scheduled_at: event.scheduled_at,
            started_at: event.started_at,
            ends_at: event.ends_at,
            finished_at: event.finished_at,
            details,
        });
    }

    Ok(Json(ListResponse::from(items)))
}

#[utoipa::path(
    get,
    path = "/api/v1/zinc/events/{event}",
    operation_id = "get_zinc_event",
    tag = "zinc",
    params(("event" = String, Path, description = "Event slug")),
    responses(
        (status = 200, description = "The special event and its standings", body = ZincEventResponse),
        (status = 404, description = "Event not found", body = ErrorResponse)
    )
)]
pub(crate) async fn get_event(
    Path(id): Path<String>,
    State(state): State<ZincApiState>,
) -> Result<Json<ZincEventResponse>, ApiError> {
    let event = zinc_event::Model::find_by_slug(&state.database, &id)
        .await?
        .ok_or_else(|| ApiError::not_found("event_not_found", "Event"))?;
    let config = event
        .parsed_config()
        .map_err(|err| ApiError::internal(&err, "event config"))?;
    let details = hydrate_details(&state, &event.id, &config)
        .await?
        .ok_or_else(|| ApiError::not_found("event_not_found", "Event"))?;

    Ok(Json(ZincEventResponse {
        status: ZincEventStatus::from_model(&event),
        id: event.id,
        name: event.name,
        scheduled_at: event.scheduled_at,
        started_at: event.started_at,
        ends_at: event.ends_at,
        finished_at: event.finished_at,
        details,
    }))
}

async fn hydrate_summary_details(
    state: &ZincApiState,
    event_id: &str,
    config: &EventConfig,
) -> Result<Option<ZincEventSummaryDetails>, ApiError> {
    match config {
        EventConfig::Endurance {
            track, hours, wind, ..
        } => {
            let Some(circuit) = load_circuit(state, track).await? else {
                return Ok(None);
            };
            let allowed_vehicles = load_event_vehicles(state, event_id).await?;
            let standing_rows = stats::event_standings(&state.database, event_id).await?;
            let drivers = i64::try_from(standing_rows.len()).unwrap_or(i64::MAX);
            let total_laps = standing_rows.iter().map(|row| row.laps_done).sum();
            let leader = match standing_rows.into_iter().next() {
                Some(first) => hydrate_standings(state, vec![first], &allowed_vehicles)
                    .await?
                    .into_iter()
                    .next(),
                None => None,
            };
            Ok(Some(ZincEventSummaryDetails::Endurance(
                ZincEnduranceSummary {
                    circuit,
                    hours: *hours,
                    wind: *wind,
                    vehicles: allowed_vehicles,
                    drivers,
                    total_laps,
                    leader,
                },
            )))
        }
    }
}

async fn hydrate_details(
    state: &ZincApiState,
    event_id: &str,
    config: &EventConfig,
) -> Result<Option<ZincEventDetails>, ApiError> {
    match config {
        EventConfig::Endurance {
            track, hours, wind, ..
        } => {
            let Some(circuit) = load_circuit(state, track).await? else {
                return Ok(None);
            };
            let allowed_vehicles = load_event_vehicles(state, event_id).await?;
            let standing_rows = stats::event_standings(&state.database, event_id).await?;
            let drivers = i64::try_from(standing_rows.len()).unwrap_or(i64::MAX);
            let total_laps = standing_rows.iter().map(|row| row.laps_done).sum();
            let standings = hydrate_standings(state, standing_rows, &allowed_vehicles).await?;
            let fastest_lap = standings
                .iter()
                .min_by_key(|row| (row.best_lap_ms, row.position))
                .map(|row| ZincEnduranceFastestLap {
                    player: row.player.clone(),
                    vehicle: row.vehicle.clone(),
                    best_lap_ms: row.best_lap_ms,
                    lap_number: row.best_lap_number,
                });
            let (incidents, recent_incidents) = load_event_incidents(state, event_id).await?;

            Ok(Some(ZincEventDetails::Endurance(ZincEnduranceDetails {
                circuit,
                hours: *hours,
                wind: *wind,
                vehicles: allowed_vehicles,
                drivers,
                total_laps,
                fastest_lap,
                standings,
                incidents,
                recent_incidents,
            })))
        }
    }
}

async fn load_circuit(
    state: &ZincApiState,
    zinc_track_id: &str,
) -> Result<Option<ZincCircuit>, ApiError> {
    let Some(zt) = zinc_track::Entity::find_by_id(zinc_track_id)
        .one(&state.database)
        .await?
    else {
        return Ok(None);
    };
    let mut summaries = TrackSummary::load_by_ids(&state.database, [zt.track_id]).await?;
    let Some(track) = summaries.remove(&zt.track_id) else {
        return Ok(None);
    };
    let name = zt.name.unwrap_or_else(|| track.name.clone());
    Ok(Some(ZincCircuit {
        id: Some(zt.id),
        name,
        track,
        layout: zt.layout,
        author: zt.author,
    }))
}

async fn load_event_vehicles(
    state: &ZincApiState,
    event_id: &str,
) -> Result<Vec<ZincCatalogueVehicle>, ApiError> {
    let resolved = zinc_event::load_vehicles(&state.database, &[event_id.to_owned()])
        .await?
        .remove(event_id)
        .unwrap_or_default();
    if resolved.is_empty() {
        return Ok(Vec::new());
    }
    let summaries = VehicleSummary::load_by_ids(
        &state.database,
        resolved.iter().map(|entry| entry.vehicle.vehicle_id),
    )
    .await?;
    let mut items: Vec<ZincCatalogueVehicle> = resolved
        .into_iter()
        .filter_map(|entry| {
            let summary = summaries.get(&entry.vehicle.vehicle_id)?.clone();
            Some(ZincCatalogueVehicle::from_model(
                &entry.vehicle,
                summary,
                entry.class_name,
            ))
        })
        .collect();
    catalogue::sort_vehicles(&mut items);
    Ok(items)
}

async fn hydrate_standings(
    state: &ZincApiState,
    rows: Vec<EventStanding>,
    allowed_vehicles: &[ZincCatalogueVehicle],
) -> Result<Vec<ZincEnduranceStanding>, ApiError> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let player_ids = rows.iter().map(|row| row.player_id);
    let missing_zv_ids: Vec<i64> = rows
        .iter()
        .map(|row| row.zinc_vehicle_id)
        .filter(|id| !allowed_vehicles.iter().any(|v| v.id == *id))
        .collect();

    let (mut players, extra_zv) = tokio::try_join!(
        PlayerSummary::load_by_ids(&state.database, player_ids),
        catalogue::load_vehicles_by_ids(state, missing_zv_ids),
    )?;

    let allowed_by_id: HashMap<i64, &ZincCatalogueVehicle> =
        allowed_vehicles.iter().map(|v| (v.id, v)).collect();

    let mut standings = Vec::with_capacity(rows.len());
    for (idx, row) in rows.into_iter().enumerate() {
        let Some(player) = players.remove(&row.player_id) else {
            continue;
        };
        let Some(vehicle) = allowed_by_id
            .get(&row.zinc_vehicle_id)
            .copied()
            .cloned()
            .or_else(|| extra_zv.get(&row.zinc_vehicle_id).cloned())
        else {
            continue;
        };
        standings.push(ZincEnduranceStanding {
            position: i64::try_from(idx + 1).unwrap_or(i64::MAX),
            player,
            vehicle,
            laps_done: row.laps_done,
            total_time_ms: row.total_time_ms,
            best_lap_ms: row.best_lap_ms,
            best_lap_number: row.best_lap_number,
        });
    }
    Ok(standings)
}

const MAX_RECENT_INCIDENTS: usize = 15;

async fn load_event_incidents(
    state: &ZincApiState,
    event_id: &str,
) -> Result<(ZincEnduranceIncidentCounts, Vec<ZincEnduranceIncident>), ApiError> {
    let rows = event_incident::Model::for_event(&state.database, event_id).await?;
    if rows.is_empty() {
        return Ok((ZincEnduranceIncidentCounts::default(), Vec::new()));
    }

    let merge_window = time::Duration::try_from(CONTACT_MERGE_WINDOW)
        .unwrap_or_else(|_| time::Duration::seconds(5));
    let mut counts = ZincEnduranceIncidentCounts::default();
    let mut seen_contacts: HashMap<(i64, i64), OffsetDateTime> = HashMap::new();
    let mut notable: Vec<&event_incident::Model> = Vec::new();

    for row in &rows {
        match row.kind {
            IncidentKind::YellowFlag => {
                counts.yellow_flags += 1;
                if notable.len() < MAX_RECENT_INCIDENTS {
                    notable.push(row);
                }
            }
            IncidentKind::Collision => {
                if let Some(other) = row.other_player_id {
                    let pair = (row.player_id.min(other), row.player_id.max(other));
                    if let Some(&prev) = seen_contacts.get(&pair)
                        && (prev - row.occurred_at).abs() <= merge_window
                    {
                        continue;
                    }
                    let _ = seen_contacts.insert(pair, row.occurred_at);
                }
                counts.collisions += 1;
                if notable.len() < MAX_RECENT_INCIDENTS {
                    notable.push(row);
                }
            }
            IncidentKind::ObjectHit => {
                counts.object_hits += 1;
            }
            IncidentKind::Penalty => {
                counts.penalties += 1;
                if notable.len() < MAX_RECENT_INCIDENTS {
                    notable.push(row);
                }
            }
            IncidentKind::BlueFlag | IncidentKind::BlueFlagYield | IncidentKind::TeleportToPits => {
            }
        }
    }

    let player_ids: HashSet<i64> = notable
        .iter()
        .flat_map(|row| std::iter::once(row.player_id).chain(row.other_player_id))
        .collect();
    let players = PlayerSummary::load_by_ids(&state.database, player_ids).await?;
    let name = |id: i64| -> String {
        players
            .get(&id)
            .map_or_else(|| format!("Driver #{id}"), |p| p.display_name.clone())
    };

    let recent = notable
        .into_iter()
        .filter_map(|row| {
            let (kind, text) = match row.kind {
                IncidentKind::YellowFlag => (
                    RaceMomentKind::YellowFlag,
                    format!("{} brought out a yellow flag.", name(row.player_id)),
                ),
                IncidentKind::Collision => {
                    let speed = row.closing_speed.unwrap_or(0.0);
                    let severity = if speed >= CONTACT_HEAVY_MPS {
                        "Heavy contact"
                    } else if speed >= CONTACT_LIGHT_MPS {
                        "Contact"
                    } else {
                        "Light contact"
                    };
                    let a = name(row.player_id);
                    let text = match row.other_player_id {
                        Some(b) => format!("{severity} between {a} and {}.", name(b)),
                        None => format!("{severity} involving {a}."),
                    };
                    (RaceMomentKind::Contact, text)
                }
                IncidentKind::Penalty => (
                    RaceMomentKind::Penalty,
                    format!("{} received a penalty.", name(row.player_id)),
                ),
                _ => return None,
            };
            Some(ZincEnduranceIncident {
                kind,
                occurred_at: row.occurred_at,
                text,
            })
        })
        .collect();

    Ok((counts, recent))
}
