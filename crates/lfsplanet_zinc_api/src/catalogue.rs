//! ZINC catalogue endpoints: vehicle classes and active race rotation.

use std::collections::{HashMap, HashSet};

use axum::{
    Json,
    extract::{Path, Query, State},
};
use lfsplanet_core::track_id::TrackId;
use lfsplanet_zinc::{
    combo_config::TimeSetting,
    models::{
        combo::{self, ComboFilter, ComboOrder},
        stats, track as zinc_track, vehicle as zinc_vehicle, vehicle_class as zinc_vehicle_class,
        vehicle_class_vehicle,
    },
    race_length::RaceLength,
    safety::SafetyMode,
};
use sea_orm::{ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder, QuerySelect};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

use super::{ZincApiState, ZincCircuit, ZincFastestLap, ZincRaceLength};
use lfsplanet_axum::{
    ApiError, ErrorResponse, ListResponse, PaginatedResponse, PaginationQuery, PlayerSummary,
    TrackSummary, VehicleSummary,
};

pub(super) fn router() -> OpenApiRouter<ZincApiState> {
    OpenApiRouter::new()
        .routes(routes!(list_vehicles))
        .routes(routes!(list_combos))
        .routes(routes!(get_combo))
}

/// A ZINC vehicle variant, with optional performance and tyre restrictions.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct ZincCatalogueVehicle {
    /// Stable ZINC vehicle spec id.
    pub(crate) id: i64,
    /// Vehicle class label (e.g. `Beginner`, `Entry`, `TB3`, `TBO`, `GT2`, `GTR`), if assigned.
    #[schema(required)]
    pub(crate) class: Option<String>,
    /// Base Live for Speed vehicle (code, name, license, image).
    pub(crate) vehicle: VehicleSummary,
    /// Added ballast in kilograms (`0`-`200`).
    h_mass: i16,
    /// Intake air restriction percentage (`0`-`50`).
    h_tres: i16,
    /// Permitted tyre compounds on every wheel; empty means unrestricted.
    tyres: Vec<String>,
}

impl ZincCatalogueVehicle {
    pub(crate) fn from_model(
        row: &zinc_vehicle::Model,
        vehicle: VehicleSummary,
        class: Option<String>,
    ) -> Self {
        Self {
            id: row.id,
            class,
            vehicle,
            h_mass: row.h_mass,
            h_tres: row.h_tres,
            tyres: row.tyres.names().into_iter().map(str::to_owned).collect(),
        }
    }
}

/// A ZINC vehicle class (e.g. `Beginner`, `Entry`, `TB3`, `TBO`, `GT2`).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct ZincVehicleClass {
    name: String,
    #[schema(required)]
    description: Option<String>,
    sort_order: i16,
    /// Vehicles in this class, ordered by name.
    vehicles: Vec<ZincCatalogueVehicle>,
}

/// A time-of-day setting that a combo may roll when loaded.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum ZincTimeSetting {
    /// Real time at the track's location.
    Live,
    /// A fixed or accelerated clock setting.
    Set {
        /// Clock time as `HH:MM`, if overridden.
        #[schema(required)]
        at: Option<String>,
        /// Calendar date as `21 Mar`, if overridden.
        #[schema(required)]
        date: Option<String>,
        /// Whole hours from UTC, if overridden.
        #[schema(required)]
        utc: Option<i8>,
        /// Time multiplier (`0` = paused, `1` = real time, higher = accelerated).
        speed: u8,
    },
}

impl From<TimeSetting> for ZincTimeSetting {
    fn from(setting: TimeSetting) -> Self {
        match setting {
            TimeSetting::Live => Self::Live,
            TimeSetting::Set {
                at,
                date,
                utc,
                speed,
            } => Self::Set {
                at: at.map(|t| t.to_string()),
                date: date.map(|d| d.to_string()),
                utc,
                speed,
            },
        }
    }
}

/// A race combo in ZINC's server rotation.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct ZincCombo {
    id: String,
    circuit: ZincCircuit,
    /// Race length, when readable.
    #[schema(required)]
    length: Option<ZincRaceLength>,
    wind: i16,
    start_order: String,
    must_pit: bool,
    races: i32,
    /// Relative rotation weight (`0` = manual `!rotate` only, `1` = normal).
    weight: f64,
    /// Effective safety rating policy for this combo (`standard`, `relaxed`, or `suspended`).
    safety_mode: SafetyMode,
    /// Optional minimum connected player count required for automatic rotation.
    #[schema(required)]
    min_players: Option<i16>,
    /// Time-of-day settings that this combo rolls between when loaded. Empty leaves the server's clock unchanged.
    times: Vec<ZincTimeSetting>,
    /// Allowed vehicles on this combo, ordered by class then name.
    vehicles: Vec<ZincCatalogueVehicle>,
    /// Overall fastest lap recorded on this combo's circuit in one of its allowed vehicles, if any.
    #[schema(required)]
    fastest_lap: Option<ZincFastestLap>,
}

/// One ZINC combo and the fastest lap recorded for each of its allowed vehicles.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct ZincComboResponse {
    combo: ZincCombo,
    /// Fastest lap per allowed ZINC vehicle on this combo's circuit, fastest first.
    fastest_laps: Vec<ZincFastestLap>,
}

#[utoipa::path(
    get,
    path = "/api/v1/zinc/vehicles",
    operation_id = "list_zinc_vehicles",
    tag = "zinc",
    responses(
        (status = 200, description = "ZINC vehicle classes and entries", body = ListResponse<ZincVehicleClass>)
    )
)]
pub(crate) async fn list_vehicles(
    State(state): State<ZincApiState>,
) -> Result<Json<ListResponse<ZincVehicleClass>>, ApiError> {
    let class_rows = zinc_vehicle_class::Entity::find()
        .order_by_asc(zinc_vehicle_class::Column::SortOrder)
        .order_by_asc(zinc_vehicle_class::Column::Name)
        .all(&state.database)
        .await?;
    let memberships = vehicle_class_vehicle::Entity::find()
        .all(&state.database)
        .await?;
    let vehicles_by_id: HashMap<i64, ZincCatalogueVehicle> = load_active_vehicles(&state)
        .await?
        .into_iter()
        .map(|v| (v.id, v))
        .collect();

    let mut by_class: HashMap<String, Vec<ZincCatalogueVehicle>> = HashMap::new();
    for m in memberships {
        if let Some(mut vehicle) = vehicles_by_id.get(&m.zinc_vehicle_id).cloned() {
            vehicle.class = Some(m.class_name.clone());
            by_class.entry(m.class_name).or_default().push(vehicle);
        }
    }
    for list in by_class.values_mut() {
        list.sort_by(|a, b| {
            a.vehicle
                .name
                .to_ascii_lowercase()
                .cmp(&b.vehicle.name.to_ascii_lowercase())
                .then_with(|| a.id.cmp(&b.id))
        });
    }

    let classes: Vec<ZincVehicleClass> = class_rows
        .into_iter()
        .filter_map(|row| {
            let vehicles = by_class.remove(&row.name).unwrap_or_default();
            (!vehicles.is_empty()).then_some(ZincVehicleClass {
                name: row.name,
                description: row.description,
                sort_order: row.sort_order,
                vehicles,
            })
        })
        .collect();

    Ok(Json(ListResponse::from(classes)))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ComboQuery {
    /// Case-insensitive search across circuit name, track code, location, layout, author, or combo id.
    q: Option<String>,
    /// Restrict to combos whose base track belongs to this location code (e.g. `BL`).
    location: Option<String>,
    /// Restrict to combos that include at least one vehicle in this class (e.g. `TB3`).
    class: Option<String>,
    /// Restrict to combos allowing this ZINC vehicle id or base vehicle code (e.g. `42` or `FXO`).
    vehicle: Option<String>,
}

#[utoipa::path(
    get,
    path = "/api/v1/zinc/combos",
    operation_id = "list_zinc_combos",
    tag = "zinc",
    params(ComboQuery, PaginationQuery),
    responses(
        (status = 200, description = "Enabled race combos in ZINC's rotation", body = PaginatedResponse<ZincCombo>),
        (status = 400, description = "Invalid pagination", body = ErrorResponse)
    )
)]
pub(crate) async fn list_combos(
    Query(query): Query<ComboQuery>,
    Query(pagination): Query<PaginationQuery>,
    State(state): State<ZincApiState>,
) -> Result<Json<PaginatedResponse<ZincCombo>>, ApiError> {
    let offset = pagination.offset()?;
    let combos_query = combo::Entity::find()
        .enabled()
        .matching(query.q.as_deref().unwrap_or(""))
        .in_location(query.location.as_deref().unwrap_or(""))
        .with_class(query.class.as_deref().unwrap_or(""))
        .with_vehicle(query.vehicle.as_deref().unwrap_or(""));
    let total_items = combos_query.clone().count(&state.database).await?;
    if pagination.per_page == 0 {
        return Ok(Json(pagination.response(Vec::new(), total_items)));
    }
    let combos = combos_query
        .in_catalogue_order()
        .offset(offset)
        .limit(pagination.per_page)
        .all(&state.database)
        .await?;
    if combos.is_empty() {
        return Ok(Json(pagination.response(Vec::new(), total_items)));
    }

    let hydrated = hydrate_combos(&state, combos).await?;

    let all_laps = stats::fastest_laps(&state.database).await?;
    let mut laps_by_key: HashMap<(TrackId, Option<&str>, i64), &stats::FastestLap> =
        HashMap::with_capacity(all_laps.len());
    for row in &all_laps {
        let Some(zv_id) = row.zinc_vehicle_id else {
            continue;
        };
        let key = (row.track_id, row.layout.as_deref(), zv_id);
        let _ = laps_by_key.entry(key).or_insert(row);
    }

    let best_per_combo: Vec<Option<stats::FastestLap>> = hydrated
        .iter()
        .map(|(track_id, combo)| {
            combo
                .vehicles
                .iter()
                .filter_map(|v| {
                    laps_by_key
                        .get(&(*track_id, combo.circuit.layout.as_deref(), v.id))
                        .copied()
                })
                .min_by_key(|lap| (lap.best_lap_ms, lap.set_at, lap.round_id))
                .cloned()
        })
        .collect();

    let players = PlayerSummary::load_by_ids(
        &state.database,
        best_per_combo.iter().flatten().map(|lap| lap.player_id),
    )
    .await?;

    let items: Vec<ZincCombo> = hydrated
        .into_iter()
        .zip(best_per_combo)
        .map(|((_, mut combo), best)| {
            combo.fastest_lap = best.and_then(|lap| ZincFastestLap::from_row(lap, &players));
            combo
        })
        .collect();

    Ok(Json(pagination.response(items, total_items)))
}

#[utoipa::path(
    get,
    path = "/api/v1/zinc/combos/{id}",
    operation_id = "get_zinc_combo",
    tag = "zinc",
    params(("id" = String, Path, description = "Combo id")),
    responses(
        (status = 200, description = "The combo and its per-vehicle fastest laps", body = ZincComboResponse),
        (status = 404, description = "Combo not found", body = ErrorResponse)
    )
)]
pub(crate) async fn get_combo(
    Path(id): Path<String>,
    State(state): State<ZincApiState>,
) -> Result<Json<ZincComboResponse>, ApiError> {
    let row = combo::Entity::find_by_id(id)
        .one(&state.database)
        .await?
        .ok_or_else(|| ApiError::not_found("combo_not_found", "Combo"))?;

    let Some((track_id, mut combo)) = hydrate_combos(&state, vec![row]).await?.pop() else {
        return Err(ApiError::not_found("combo_not_found", "Combo"));
    };

    let allowed_ids: Vec<i64> = combo.vehicles.iter().map(|v| v.id).collect();
    let lap_rows = stats::circuit_fastest_laps(
        &state.database,
        track_id,
        combo.circuit.layout.as_deref(),
        &allowed_ids,
    )
    .await?;

    let players =
        PlayerSummary::load_by_ids(&state.database, lap_rows.iter().map(|row| row.player_id))
            .await?;
    let fastest_laps: Vec<ZincFastestLap> = lap_rows
        .into_iter()
        .filter_map(|lap| ZincFastestLap::from_row(lap, &players))
        .collect();
    combo.fastest_lap = fastest_laps.first().cloned();

    Ok(Json(ZincComboResponse {
        combo,
        fastest_laps,
    }))
}

async fn load_combo_vehicles(
    state: &ZincApiState,
    combo_ids: &[String],
) -> Result<HashMap<String, Vec<ZincCatalogueVehicle>>, ApiError> {
    let resolved = combo::load_vehicles(&state.database, combo_ids).await?;
    let summaries = VehicleSummary::load_by_ids(
        &state.database,
        resolved
            .values()
            .flatten()
            .map(|entry| entry.vehicle.vehicle_id),
    )
    .await?;

    let mut vehicles_by_combo: HashMap<String, Vec<ZincCatalogueVehicle>> =
        HashMap::with_capacity(resolved.len());
    for (combo_id, items) in resolved {
        let vehicles = items
            .into_iter()
            .filter_map(|item| {
                let vehicle = summaries.get(&item.vehicle.vehicle_id)?.clone();
                Some(ZincCatalogueVehicle::from_model(
                    &item.vehicle,
                    vehicle,
                    item.class_name,
                ))
            })
            .collect();
        let _ = vehicles_by_combo.insert(combo_id, vehicles);
    }
    Ok(vehicles_by_combo)
}

async fn hydrate_combos(
    state: &ZincApiState,
    combos: Vec<combo::Model>,
) -> Result<Vec<(TrackId, ZincCombo)>, ApiError> {
    let combo_ids: Vec<String> = combos.iter().map(|c| c.id.clone()).collect();
    let track_ids: HashSet<String> = combos.iter().map(|c| c.zinc_track_id.clone()).collect();

    let zinc_tracks: HashMap<String, zinc_track::Model> = zinc_track::Entity::find()
        .filter(zinc_track::Column::Id.is_in(track_ids))
        .all(&state.database)
        .await?
        .into_iter()
        .map(|t| (t.id.clone(), t))
        .collect();

    let track_summaries =
        TrackSummary::load_by_ids(&state.database, zinc_tracks.values().map(|t| t.track_id))
            .await?;

    let mut vehicles_by_combo = load_combo_vehicles(state, &combo_ids).await?;

    let mut items = Vec::with_capacity(combos.len());
    for row in combos {
        let Some(zt) = zinc_tracks.get(&row.zinc_track_id) else {
            continue;
        };
        let Some(track_summary) = track_summaries.get(&zt.track_id) else {
            continue;
        };
        let mut vehicles = vehicles_by_combo.remove(&row.id).unwrap_or_default();
        vehicles.sort_by(|a, b| {
            a.class
                .as_deref()
                .unwrap_or("")
                .cmp(b.class.as_deref().unwrap_or(""))
                .then_with(|| {
                    a.vehicle
                        .name
                        .to_ascii_lowercase()
                        .cmp(&b.vehicle.name.to_ascii_lowercase())
                })
                .then_with(|| a.id.cmp(&b.id))
        });

        let length =
            RaceLength::from_columns(&row.race_length_kind, Some(row.race_length)).map(Into::into);
        let safety_mode = row.safety_mode;
        let times: Vec<ZincTimeSetting> = Vec::<TimeSetting>::deserialize(&row.times)
            .unwrap_or_default()
            .into_iter()
            .map(Into::into)
            .collect();
        let circuit_name = zt
            .name
            .clone()
            .unwrap_or_else(|| track_summary.name.clone());

        items.push((
            zt.track_id,
            ZincCombo {
                id: row.id,
                circuit: ZincCircuit {
                    id: Some(zt.id.clone()),
                    name: circuit_name,
                    track: track_summary.clone(),
                    layout: zt.layout.clone(),
                    author: zt.author.clone(),
                },
                length,
                wind: row.wind,
                start_order: row.start_order,
                must_pit: row.must_pit,
                races: row.races,
                weight: row.weight,
                safety_mode,
                min_players: row.min_players,
                times,
                vehicles,
                fastest_lap: None,
            },
        ));
    }

    Ok(items)
}

async fn load_active_vehicles(state: &ZincApiState) -> Result<Vec<ZincCatalogueVehicle>, ApiError> {
    let rows = zinc_vehicle::Entity::find()
        .filter(zinc_vehicle::Column::Active.eq(true))
        .all(&state.database)
        .await?;
    if rows.is_empty() {
        return Ok(Vec::new());
    }

    let summaries =
        VehicleSummary::load_by_ids(&state.database, rows.iter().map(|v| v.vehicle_id)).await?;

    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let vehicle = summaries.get(&row.vehicle_id)?.clone();
            Some(ZincCatalogueVehicle::from_model(&row, vehicle, None))
        })
        .collect())
}

pub(crate) fn sort_vehicles(vehicles: &mut [ZincCatalogueVehicle]) {
    vehicles.sort_by(|a, b| {
        a.class
            .as_deref()
            .unwrap_or("")
            .cmp(b.class.as_deref().unwrap_or(""))
            .then_with(|| {
                a.vehicle
                    .name
                    .to_ascii_lowercase()
                    .cmp(&b.vehicle.name.to_ascii_lowercase())
            })
            .then_with(|| a.id.cmp(&b.id))
    });
}

pub(crate) async fn load_vehicles_by_ids(
    state: &ZincApiState,
    ids: impl IntoIterator<Item = i64>,
) -> Result<HashMap<i64, ZincCatalogueVehicle>, ApiError> {
    let ids: HashSet<i64> = ids.into_iter().collect();
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows = zinc_vehicle::Entity::find()
        .filter(zinc_vehicle::Column::Id.is_in(ids))
        .all(&state.database)
        .await?;
    if rows.is_empty() {
        return Ok(HashMap::new());
    }
    let summaries =
        VehicleSummary::load_by_ids(&state.database, rows.iter().map(|v| v.vehicle_id)).await?;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let vehicle = summaries.get(&row.vehicle_id)?.clone();
            Some((
                row.id,
                ZincCatalogueVehicle::from_model(&row, vehicle, None),
            ))
        })
        .collect())
}
