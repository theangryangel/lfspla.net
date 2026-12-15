//! ZINC catalogue endpoints: the vehicle unlock ladder and active race rotation.

use std::collections::{HashMap, HashSet};

use axum::{
    Json,
    extract::{Path, State},
};
use lfsplanet_core::{models::vehicle as core_vehicle, track_id::TrackId};
use lfsplanet_zinc::{
    models::{
        combo, combo_vehicle, stats, track as zinc_track, vehicle as zinc_vehicle,
        vehicle_class as zinc_vehicle_class,
    },
    race_length::RaceLength,
    safety::{SafetyMode, hundredths_to_f64},
};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, QueryOrder};
use serde::Serialize;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use super::{ZincApiState, ZincCircuit, ZincFastestLap, ZincRaceLength};
use lfsplanet_api_core::{ApiError, ErrorResponse, ListResponse, VehicleSummary, attachments};

pub(super) fn router() -> OpenApiRouter<ZincApiState> {
    OpenApiRouter::new()
        .routes(routes!(list_vehicles))
        .routes(routes!(list_combos))
        .routes(routes!(get_combo))
}

/// A vehicle on ZINC's unlock ladder, with optional performance restrictions.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct ZincLadderVehicle {
    /// ZINC's slug identifier (e.g. `xfg`, `fxo3`, `fz2`).
    id: String,
    /// Display name for this entry (ZINC override if set, otherwise the base vehicle's name).
    name: String,
    /// Vehicle class label (e.g. `Starter`, `TB3`, `TBO`, `GT2`, `GTR`), if assigned.
    #[schema(required)]
    class: Option<String>,
    /// Base Live for Speed vehicle (code, name, license, image).
    vehicle: VehicleSummary,
    /// Points required to unlock this vehicle (`0` = starter).
    points_required: i32,
    /// Added ballast in kilograms (`0`-`200`).
    h_mass: i16,
    /// Intake air restriction percentage (`0`-`50`).
    h_tres: i16,
    /// Permitted tyre compounds on every wheel; empty means unrestricted.
    tyres: Vec<String>,
    /// Optional minimum safety rating (`0.00`-`4.99`) configured for this vehicle.
    #[schema(required)]
    min_safety_rating: Option<f64>,
}

/// A vehicle class on ZINC's unlock ladder (e.g. `Starter`, `TB3`, `TBO`, `GT2`).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct ZincVehicleClass {
    name: String,
    #[schema(required)]
    description: Option<String>,
    sort_order: i16,
    /// Vehicles in this class, ordered by points required then name.
    vehicles: Vec<ZincLadderVehicle>,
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
    /// Optional minimum safety rating (`0.00`-`4.99`) configured for this combo.
    #[schema(required)]
    min_safety_rating: Option<f64>,
    /// Optional minimum connected player count required for automatic rotation.
    #[schema(required)]
    min_players: Option<i16>,
    /// Allowed vehicles on this combo, ordered by points required, class, then name.
    vehicles: Vec<ZincLadderVehicle>,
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
        (status = 200, description = "Vehicle classes and entries on ZINC's unlock ladder", body = ListResponse<ZincVehicleClass>)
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

    let mut vehicles = load_ladder_vehicles(&state, None).await?;
    vehicles.sort_by(|a, b| {
        a.points_required
            .cmp(&b.points_required)
            .then_with(|| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            })
            .then_with(|| a.id.cmp(&b.id))
    });

    let mut by_class: HashMap<String, Vec<ZincLadderVehicle>> = HashMap::new();
    for vehicle in vehicles {
        let key = vehicle
            .class
            .clone()
            .unwrap_or_else(|| "Unclassified".to_owned());
        by_class.entry(key).or_default().push(vehicle);
    }

    let mut classes: Vec<ZincVehicleClass> = class_rows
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

    let mut extras: Vec<_> = by_class.into_iter().collect();
    extras.sort_by(|(a, _), (b, _)| a.cmp(b));
    let base_order = classes
        .iter()
        .map(|c| c.sort_order)
        .max()
        .map_or(0, |max| max.saturating_add(1));
    classes.extend(
        extras
            .into_iter()
            .enumerate()
            .map(|(idx, (name, vehicles))| ZincVehicleClass {
                name,
                description: None,
                sort_order: base_order.saturating_add(i16::try_from(idx).unwrap_or(0)),
                vehicles,
            }),
    );

    Ok(Json(ListResponse::from(classes)))
}

#[utoipa::path(
    get,
    path = "/api/v1/zinc/combos",
    operation_id = "list_zinc_combos",
    tag = "zinc",
    responses(
        (status = 200, description = "Enabled race combos in ZINC's rotation", body = ListResponse<ZincCombo>)
    )
)]
pub(crate) async fn list_combos(
    State(state): State<ZincApiState>,
) -> Result<Json<ListResponse<ZincCombo>>, ApiError> {
    let combos = combo::Entity::find()
        .filter(combo::Column::Enabled.eq(true))
        .all(&state.database)
        .await?;
    if combos.is_empty() {
        return Ok(Json(ListResponse::from(Vec::new())));
    }

    let hydrated = hydrate_combos(&state, combos).await?;

    let all_laps = stats::fastest_laps(&state.database).await?;
    let mut laps_by_key: HashMap<(TrackId, Option<&str>, &str), &stats::FastestLap> =
        HashMap::with_capacity(all_laps.len());
    for row in &all_laps {
        let Some(zv_id) = row.zinc_vehicle_id.as_deref() else {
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
                        .get(&(*track_id, combo.circuit.layout.as_deref(), v.id.as_str()))
                        .copied()
                })
                .min_by_key(|lap| (lap.best_lap_ms, lap.set_at, lap.round_id))
                .cloned()
        })
        .collect();

    let players = super::players(
        &state,
        best_per_combo.iter().flatten().map(|lap| lap.player_id),
    )
    .await?;

    let mut items: Vec<ZincCombo> = hydrated
        .into_iter()
        .zip(best_per_combo)
        .map(|((_, mut combo), best)| {
            combo.fastest_lap = best.and_then(|lap| ZincFastestLap::from_row(lap, &players));
            combo
        })
        .collect();

    items.sort_by(|a, b| {
        a.circuit
            .name
            .to_ascii_lowercase()
            .cmp(&b.circuit.name.to_ascii_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });
    Ok(Json(ListResponse::from(items)))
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

    let allowed_ids: Vec<String> = combo.vehicles.iter().map(|v| v.id.clone()).collect();
    let lap_rows = stats::circuit_fastest_laps(
        &state.database,
        track_id,
        combo.circuit.layout.as_deref(),
        &allowed_ids,
    )
    .await?;

    let players = super::players(&state, lap_rows.iter().map(|row| row.player_id)).await?;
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

async fn hydrate_combos(
    state: &ZincApiState,
    combos: Vec<combo::Model>,
) -> Result<Vec<(TrackId, ZincCombo)>, ApiError> {
    let combo_ids: Vec<String> = combos.iter().map(|c| c.id.clone()).collect();
    let track_ids: Vec<String> = combos
        .iter()
        .map(|c| c.zinc_track_id.clone())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();

    let zinc_tracks: HashMap<String, zinc_track::Model> = zinc_track::Entity::find()
        .filter(zinc_track::Column::Id.is_in(track_ids))
        .all(&state.database)
        .await?
        .into_iter()
        .map(|t| (t.id.clone(), t))
        .collect();

    let track_summaries =
        super::load_track_summaries(state, zinc_tracks.values().map(|t| t.track_id)).await?;

    let combo_vehicles = combo_vehicle::Entity::find()
        .filter(combo_vehicle::Column::ComboId.is_in(combo_ids))
        .all(&state.database)
        .await?;
    let needed_vehicle_ids: HashSet<String> = combo_vehicles
        .iter()
        .map(|row| row.zinc_vehicle_id.clone())
        .collect();
    let ladder_by_id: HashMap<String, ZincLadderVehicle> =
        load_ladder_vehicles(state, Some(&needed_vehicle_ids))
            .await?
            .into_iter()
            .map(|v| (v.id.clone(), v))
            .collect();

    let mut vehicles_by_combo: HashMap<String, Vec<ZincLadderVehicle>> = HashMap::new();
    for entry in combo_vehicles {
        if let Some(vehicle) = ladder_by_id.get(&entry.zinc_vehicle_id).cloned() {
            vehicles_by_combo
                .entry(entry.combo_id)
                .or_default()
                .push(vehicle);
        }
    }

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
            a.points_required
                .cmp(&b.points_required)
                .then_with(|| {
                    a.class
                        .as_deref()
                        .unwrap_or("")
                        .cmp(b.class.as_deref().unwrap_or(""))
                })
                .then_with(|| {
                    a.name
                        .to_ascii_lowercase()
                        .cmp(&b.name.to_ascii_lowercase())
                })
                .then_with(|| a.id.cmp(&b.id))
        });

        let length =
            RaceLength::from_columns(&row.race_length_kind, Some(row.race_length)).map(Into::into);
        let safety_mode = row.effective_safety_mode(zt);
        let min_safety_rating = row.min_safety_rating.map(hundredths_to_f64);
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
                min_safety_rating,
                min_players: row.min_players,
                vehicles,
                fastest_lap: None,
            },
        ));
    }

    Ok(items)
}

async fn load_ladder_vehicles(
    state: &ZincApiState,
    filter_ids: Option<&HashSet<String>>,
) -> Result<Vec<ZincLadderVehicle>, ApiError> {
    let rows = match filter_ids {
        Some(ids) if ids.is_empty() => return Ok(Vec::new()),
        Some(ids) => {
            zinc_vehicle::Entity::find()
                .filter(zinc_vehicle::Column::Id.is_in(ids.iter().cloned()))
                .all(&state.database)
                .await?
        }
        None => zinc_vehicle::Entity::find().all(&state.database).await?,
    };
    if rows.is_empty() {
        return Ok(Vec::new());
    }

    let core_ids: Vec<_> = rows
        .iter()
        .map(|v| v.vehicle_id)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let core_vehicles: Vec<core_vehicle::Model> = core_vehicle::Entity::find()
        .filter(core_vehicle::Column::Id.is_in(core_ids))
        .all(&state.database)
        .await?;
    let attachments = attachments::load(
        &state.database,
        core_vehicles.iter().filter_map(|v| v.image_attachment_id),
    )
    .await?;
    let summaries: HashMap<_, _> = core_vehicles
        .into_iter()
        .map(|v| (v.id, VehicleSummary::from_record(v, &attachments)))
        .collect();

    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let vehicle = summaries.get(&row.vehicle_id)?;
            Some(ZincLadderVehicle {
                id: row.id,
                name: row.name.unwrap_or_else(|| vehicle.name.clone()),
                class: row.class,
                vehicle: vehicle.clone(),
                points_required: row.points_required,
                h_mass: row.h_mass,
                h_tres: row.h_tres,
                tyres: row.tyres.names().into_iter().map(str::to_owned).collect(),
                min_safety_rating: row.min_safety_rating.map(hundredths_to_f64),
            })
        })
        .collect())
}
