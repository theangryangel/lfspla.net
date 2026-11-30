use std::collections::{BTreeMap, BTreeSet};

use anyhow::ensure;
use insim::core::vehicle::Vehicle;
use lfsplanet_core::{models as core_models, track_id::TrackId, vehicle_id::VehicleId};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, DatabaseTransaction, EntityTrait, IntoActiveModel, QueryFilter,
    QueryOrder, QuerySelect,
};

use super::{
    Applied, SourceCombo, SourceTrack, SourceVehicles, ZincComboDefinition, ZincTrackDefinition,
    ZincVehiclesDefinition,
};
use crate::{
    models::{
        combo, combo_vehicle, track as zinc_track, vehicle as zinc_vehicle,
        vehicle_class as zinc_vehicle_class,
    },
    safety::f64_to_hundredths,
};

/// Apply ZINC catalogue documents inside the caller's catalogue transaction.
pub async fn apply(
    transaction: &DatabaseTransaction,
    vehicles: &[SourceVehicles],
    tracks: &[SourceTrack],
    combos: &[SourceCombo],
) -> anyhow::Result<Applied> {
    if vehicles.is_empty() && tracks.is_empty() && combos.is_empty() {
        return Ok(Applied::default());
    }
    check_core_references(transaction, vehicles, tracks).await?;

    let mut applied = Applied::default();
    let (stale_classes, stale_vehicles) = if let Some(source_vehicles) = vehicles.first() {
        let (classes_changed, stale_classes) =
            upsert_vehicle_classes(transaction, &source_vehicles.definition).await?;
        let (vehicles_changed, stale_vehicles) =
            upsert_vehicles(transaction, &source_vehicles.definition).await?;
        applied.vehicles_changed = classes_changed || vehicles_changed;
        (stale_classes, stale_vehicles)
    } else {
        (Vec::new(), Vec::new())
    };

    for source_track in tracks {
        let id = source_track.definition.resolved_id(&source_track.source)?;
        if apply_track(transaction, &id, &source_track.definition).await? {
            applied.tracks.push(id);
        }
    }

    let vehicles_by_class = check_zinc_references(transaction, combos).await?;

    for source_combo in combos {
        let id = source_combo.definition.resolved_id(&source_combo.source)?;
        if apply_combo(
            transaction,
            &id,
            &source_combo.definition,
            &vehicles_by_class,
        )
        .await?
        {
            applied.combos.push(id);
        }
    }

    if !stale_vehicles.is_empty() {
        let _ = zinc_vehicle::Entity::delete_many()
            .filter(zinc_vehicle::Column::Id.is_in(stale_vehicles))
            .exec(transaction)
            .await?;
        applied.vehicles_changed = true;
    }

    if !stale_classes.is_empty() {
        let _ = zinc_vehicle_class::Entity::delete_many()
            .filter(zinc_vehicle_class::Column::Name.is_in(stale_classes))
            .exec(transaction)
            .await?;
        applied.vehicles_changed = true;
    }

    Ok(applied)
}

async fn check_core_references(
    transaction: &DatabaseTransaction,
    vehicles: &[SourceVehicles],
    tracks: &[SourceTrack],
) -> anyhow::Result<()> {
    let referenced_tracks: BTreeSet<String> = tracks
        .iter()
        .map(|track| track.definition.track.to_string())
        .collect();
    let missing_tracks = if referenced_tracks.is_empty() {
        Vec::new()
    } else {
        let found: Vec<TrackId> = core_models::track::Entity::find()
            .select_only()
            .column(core_models::track::Column::Id)
            .filter(
                core_models::track::Column::Id
                    .is_in(tracks.iter().map(|track| TrackId(track.definition.track))),
            )
            .into_tuple()
            .all(transaction)
            .await?;
        missing_from(&referenced_tracks, found.iter().map(ToString::to_string))
    };

    let all_vehicles: Vec<Vehicle> = vehicles
        .iter()
        .flat_map(|v| {
            v.definition
                .classes
                .iter()
                .flat_map(|class| class.vehicles.iter().map(|entry| entry.vehicle))
        })
        .collect();
    let referenced_vehicles: BTreeSet<String> =
        all_vehicles.iter().map(ToString::to_string).collect();
    let missing_vehicles = if referenced_vehicles.is_empty() {
        Vec::new()
    } else {
        let found: Vec<VehicleId> = core_models::vehicle::Entity::find()
            .select_only()
            .column(core_models::vehicle::Column::Id)
            .filter(core_models::vehicle::Column::Id.is_in(all_vehicles.into_iter().map(VehicleId)))
            .into_tuple()
            .all(transaction)
            .await?;
        missing_from(&referenced_vehicles, found.iter().map(ToString::to_string))
    };

    ensure!(
        missing_tracks.is_empty() && missing_vehicles.is_empty(),
        "zinc catalogue names {} missing from the core catalogue; seed them, or run \
         `lfsplanet vehicles sync` for mods",
        [
            list("track", &missing_tracks),
            list("vehicle", &missing_vehicles),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" and "),
    );
    Ok(())
}

async fn check_zinc_references(
    transaction: &DatabaseTransaction,
    combos: &[SourceCombo],
) -> anyhow::Result<BTreeMap<String, Vec<String>>> {
    if combos.is_empty() {
        return Ok(BTreeMap::new());
    }
    let referenced_tracks: BTreeSet<String> = combos
        .iter()
        .map(|combo| combo.definition.track.clone())
        .collect();
    let found_tracks: Vec<String> = zinc_track::Entity::find()
        .select_only()
        .column(zinc_track::Column::Id)
        .filter(zinc_track::Column::Id.is_in(referenced_tracks.iter().cloned()))
        .into_tuple()
        .all(transaction)
        .await?;
    let missing_tracks = missing_from(&referenced_tracks, found_tracks);

    let all_zinc_vehicles = zinc_vehicle::Entity::find().all(transaction).await?;
    let known_vehicle_ids: BTreeSet<String> =
        all_zinc_vehicles.iter().map(|v| v.id.clone()).collect();
    let mut vehicles_by_class: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for v in &all_zinc_vehicles {
        if let Some(class) = &v.class {
            vehicles_by_class
                .entry(class.trim().to_lowercase())
                .or_default()
                .push(v.id.clone());
        }
    }

    let referenced_vehicles: BTreeSet<String> = combos
        .iter()
        .flat_map(|combo| combo.definition.vehicles.iter().map(|id| id.to_lowercase()))
        .collect();
    let missing_vehicles: Vec<String> = referenced_vehicles
        .difference(&known_vehicle_ids)
        .cloned()
        .collect();

    let missing_classes: Vec<String> = combos
        .iter()
        .flat_map(|combo| combo.definition.classes.iter())
        .map(|class| class.trim().to_owned())
        .filter(|class| !vehicles_by_class.contains_key(&class.to_lowercase()))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();

    ensure!(
        missing_tracks.is_empty() && missing_vehicles.is_empty() && missing_classes.is_empty(),
        "zinc combos reference {} missing from ZINC's catalogue; seed assets/zinc/tracks/ and assets/zinc/vehicles.yaml first",
        [
            list("zinc track", &missing_tracks),
            list("zinc vehicle", &missing_vehicles),
            list("zinc class", &missing_classes),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", "),
    );
    Ok(vehicles_by_class)
}

fn missing_from(
    referenced: &BTreeSet<String>,
    found: impl IntoIterator<Item = String>,
) -> Vec<String> {
    let found: BTreeSet<String> = found.into_iter().collect();
    referenced.difference(&found).cloned().collect()
}

fn list(kind: &str, ids: &[String]) -> String {
    match ids {
        [] => String::new(),
        [id] => format!("{kind} {id}"),
        ids => format!("{kind}s {}", ids.join(", ")),
    }
}

async fn sync_rows<M, A>(
    transaction: &DatabaseTransaction,
    existing: BTreeMap<String, M>,
    desired: BTreeMap<String, M>,
) -> anyhow::Result<(bool, Vec<String>)>
where
    M: PartialEq + IntoActiveModel<A>,
    A: ActiveModelTrait + sea_orm::ActiveModelBehavior + Send,
    <A::Entity as EntityTrait>::Model: IntoActiveModel<A>,
{
    let stale: Vec<String> = existing
        .keys()
        .filter(|key| !desired.contains_key(*key))
        .cloned()
        .collect();

    let mut changed = false;
    for (key, target) in desired {
        match existing.get(&key) {
            Some(old) if old == &target => {}
            other => {
                upsert_one(transaction, other.is_some(), target).await?;
                changed = true;
            }
        }
    }
    Ok((changed, stale))
}

async fn upsert_one<M, A>(
    transaction: &DatabaseTransaction,
    is_update: bool,
    model: M,
) -> anyhow::Result<()>
where
    M: IntoActiveModel<A>,
    A: ActiveModelTrait + sea_orm::ActiveModelBehavior + Send,
    <A::Entity as EntityTrait>::Model: IntoActiveModel<A>,
{
    let active = model.into_active_model().reset_all();
    if is_update {
        let _ = active.update(transaction).await?;
    } else {
        let _ = active.insert(transaction).await?;
    }
    Ok(())
}

async fn upsert_vehicle_classes(
    transaction: &DatabaseTransaction,
    definition: &ZincVehiclesDefinition,
) -> anyhow::Result<(bool, Vec<String>)> {
    let existing = zinc_vehicle_class::Entity::find()
        .all(transaction)
        .await?
        .into_iter()
        .map(|row| (row.name.clone(), row))
        .collect();

    let desired = definition
        .classes
        .iter()
        .enumerate()
        .map(|(index, class)| {
            let name = class.name.trim().to_owned();
            let model = zinc_vehicle_class::Model {
                name: name.clone(),
                description: class
                    .description
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned),
                sort_order: i16::try_from(index).expect("validated above"),
            };
            (name, model)
        })
        .collect();

    sync_rows(transaction, existing, desired).await
}

async fn upsert_vehicles(
    transaction: &DatabaseTransaction,
    definition: &ZincVehiclesDefinition,
) -> anyhow::Result<(bool, Vec<String>)> {
    let existing = zinc_vehicle::Entity::find()
        .all(transaction)
        .await?
        .into_iter()
        .map(|row| (row.id.clone(), row))
        .collect();

    let desired = definition
        .classes
        .iter()
        .flat_map(|class| {
            let class_name = class.name.trim().to_owned();
            class.vehicles.iter().map(move |entry| {
                let id = entry.resolved_id();
                let model = zinc_vehicle::Model {
                    id: id.clone(),
                    vehicle_id: VehicleId(entry.vehicle),
                    name: entry.name.clone(),
                    class: Some(class_name.clone()),
                    points_required: i32::try_from(entry.points_required).expect("validated above"),
                    h_mass: i16::from(entry.h_mass),
                    h_tres: i16::from(entry.h_tres),
                    tyres: entry.tyres.clone(),
                    min_safety_rating: entry
                        .min_safety_rating
                        .map(|value| f64_to_hundredths(value).expect("validated above")),
                };
                (id, model)
            })
        })
        .collect();

    sync_rows(transaction, existing, desired).await
}

async fn apply_track(
    transaction: &DatabaseTransaction,
    id: &str,
    definition: &ZincTrackDefinition,
) -> anyhow::Result<bool> {
    let existing = zinc_track::Entity::find_by_id(id).one(transaction).await?;
    let desired = zinc_track::Model {
        id: id.to_owned(),
        track_id: TrackId(definition.track),
        name: definition.name.clone(),
        layout: definition.layout.clone(),
        times: serde_json::to_value(&definition.times)?,
        safety_mode: definition.safety,
    };
    if existing.as_ref() == Some(&desired) {
        return Ok(false);
    }
    upsert_one(transaction, existing.is_some(), desired).await?;
    Ok(true)
}

async fn apply_combo(
    transaction: &DatabaseTransaction,
    id: &str,
    definition: &ZincComboDefinition,
    vehicles_by_class: &BTreeMap<String, Vec<String>>,
) -> anyhow::Result<bool> {
    let existing = combo::Entity::find_by_id(id).one(transaction).await?;
    let existing_vehicles: BTreeSet<String> = combo_vehicle::Entity::find()
        .filter(combo_vehicle::Column::ComboId.eq(id))
        .order_by_asc(combo_vehicle::Column::ZincVehicleId)
        .all(transaction)
        .await?
        .into_iter()
        .map(|row| row.zinc_vehicle_id)
        .collect();

    let (kind, count) = definition.length.to_columns();
    let desired = combo::Model {
        id: id.to_owned(),
        zinc_track_id: definition.track.clone(),
        race_length_kind: kind.to_owned(),
        race_length: count.expect("RaceLength always has a count"),
        wind: i16::from(definition.wind),
        start_order: definition.start.as_str().to_owned(),
        must_pit: definition.must_pit,
        races: i32::try_from(definition.races).expect("validated above"),
        times: definition
            .times
            .as_ref()
            .map(serde_json::to_value)
            .transpose()?,
        safety_mode: definition.safety,
        min_safety_rating: definition
            .min_safety_rating
            .map(|value| f64_to_hundredths(value).expect("validated above")),
        enabled: definition.enabled,
    };

    let mut desired_vehicles: BTreeSet<String> = definition
        .vehicles
        .iter()
        .map(|vehicle| vehicle.to_lowercase())
        .collect();
    for class in &definition.classes {
        if let Some(ids) = vehicles_by_class.get(&class.trim().to_lowercase()) {
            desired_vehicles.extend(ids.iter().cloned());
        }
    }

    let combo_changed = existing.as_ref() != Some(&desired);
    let vehicles_changed = existing_vehicles != desired_vehicles;
    if !combo_changed && !vehicles_changed {
        return Ok(false);
    }

    if combo_changed {
        upsert_one(transaction, existing.is_some(), desired).await?;
    }

    if vehicles_changed {
        let _ = combo_vehicle::Entity::delete_many()
            .filter(combo_vehicle::Column::ComboId.eq(id))
            .exec(transaction)
            .await?;
        for zinc_vehicle_id in desired_vehicles {
            let row = combo_vehicle::Model {
                combo_id: id.to_owned(),
                zinc_vehicle_id,
            };
            let _ = row.into_active_model().insert(transaction).await?;
        }
    }

    Ok(true)
}
