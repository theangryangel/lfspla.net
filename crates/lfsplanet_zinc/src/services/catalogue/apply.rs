use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use anyhow::{Context, ensure};
use insim::core::vehicle::Vehicle;
use lfsplanet_core::{models as core_models, track_id::TrackId, vehicle_id::VehicleId};
use sea_orm::{
    ActiveModelTrait,
    ActiveValue::{NotSet, Set},
    ColumnTrait, DatabaseTransaction, EntityTrait, IntoActiveModel, QueryFilter, QuerySelect,
};

use super::{
    Applied, ComboVehicleRef, SourceClasses, SourceEvent, SourceTrack, ZincClassesDefinition,
    ZincComboDefinition, ZincEventDefinition, ZincTrackDefinition, ZincVehicleEntry,
};
use crate::models::{
    combo, combo_class, combo_vehicle, event as zinc_event, event_vehicle, track as zinc_track,
    vehicle as zinc_vehicle, vehicle_class as zinc_vehicle_class, vehicle_class_vehicle,
};

type SpecKey = (String, i16, i16, Vec<&'static str>);

fn spec_key(
    vehicle_id: VehicleId,
    h_mass: i16,
    h_tres: i16,
    tyres: &crate::tyres::TyreChoices,
) -> SpecKey {
    (
        vehicle_id.to_string(),
        h_mass,
        h_tres,
        tyres.canonical().names(),
    )
}

fn entry_spec_key(entry: &ZincVehicleEntry) -> SpecKey {
    spec_key(
        VehicleId(entry.vehicle),
        i16::from(entry.h_mass),
        i16::from(entry.h_tres),
        &entry.tyres,
    )
}

/// Apply ZINC catalogue documents inside the caller's catalogue transaction.
pub async fn apply(
    transaction: &DatabaseTransaction,
    classes: &[SourceClasses],
    tracks: &[SourceTrack],
) -> anyhow::Result<Applied> {
    if classes.is_empty() && tracks.is_empty() {
        return Ok(Applied::default());
    }

    let mut all_combos: Vec<(String, String, &ZincComboDefinition)> = Vec::new();
    for source_track in tracks {
        let track_id = source_track.definition.resolved_id(&source_track.source)?;
        for entry in &source_track.definition.combos {
            let combo_id = entry.resolved_id(&track_id)?;
            all_combos.push((combo_id, track_id.clone(), entry));
        }
    }

    check_core_references(transaction, classes, tracks, &all_combos).await?;

    let mut applied = Applied::default();

    let (spec_ids, specs_changed) =
        sync_vehicle_specs(transaction, classes.first(), &all_combos).await?;
    if specs_changed {
        applied.vehicles_changed = true;
    }

    if let Some(source_classes) = classes.first() {
        let (classes_changed, stale_classes) =
            upsert_vehicle_classes(transaction, &source_classes.definition).await?;
        let memberships_changed =
            sync_class_memberships(transaction, &source_classes.definition, &spec_ids).await?;
        if classes_changed || memberships_changed {
            applied.vehicles_changed = true;
        }
        if !stale_classes.is_empty() {
            let _ = zinc_vehicle_class::Entity::delete_many()
                .filter(zinc_vehicle_class::Column::Name.is_in(stale_classes))
                .exec(transaction)
                .await?;
            applied.vehicles_changed = true;
        }
    }

    for source_track in tracks {
        let id = source_track.definition.resolved_id(&source_track.source)?;
        if apply_track(transaction, &id, &source_track.definition).await? {
            applied.tracks.push(id);
        }
    }

    if !all_combos.is_empty() {
        let class_index = load_class_index(transaction, &all_combos).await?;
        for (combo_id, track_id, def) in &all_combos {
            if apply_combo(
                transaction,
                combo_id,
                track_id,
                def,
                &class_index,
                &spec_ids,
            )
            .await?
            {
                applied.combos.push(combo_id.clone());
            }
        }
    }

    // On a full ZINC seed (classes + combos present), auto-retire any enabled
    // combos no longer declared in assets rather than leaving zombies rotating.
    if !classes.is_empty() && !all_combos.is_empty() {
        let seeded_ids: HashSet<&str> = all_combos.iter().map(|(id, _, _)| id.as_str()).collect();
        let enabled_combos = combo::Entity::find()
            .filter(combo::Column::Enabled.eq(true))
            .all(transaction)
            .await?;
        for row in enabled_combos {
            if !seeded_ids.contains(row.id.as_str()) {
                let id = row.id.clone();
                let mut active = row.into_active_model();
                active.enabled = Set(false);
                let _ = active.update(transaction).await?;
                applied.combos.push(id);
            }
        }
    }

    Ok(applied)
}

async fn check_core_references(
    transaction: &DatabaseTransaction,
    classes: &[SourceClasses],
    tracks: &[SourceTrack],
    combos: &[(String, String, &ZincComboDefinition)],
) -> anyhow::Result<()> {
    let track_ids: HashSet<TrackId> = tracks
        .iter()
        .map(|track| TrackId(track.definition.track))
        .collect();
    let referenced_tracks: BTreeSet<String> = track_ids.iter().map(ToString::to_string).collect();
    let missing_tracks = if track_ids.is_empty() {
        Vec::new()
    } else {
        let found: Vec<TrackId> = core_models::track::Entity::find()
            .select_only()
            .column(core_models::track::Column::Id)
            .filter(core_models::track::Column::Id.is_in(track_ids))
            .into_tuple()
            .all(transaction)
            .await?;
        missing_from(&referenced_tracks, found.iter().map(ToString::to_string))
    };

    let mut vehicle_ids: HashSet<VehicleId> = classes
        .iter()
        .flat_map(|c| {
            c.definition
                .classes
                .iter()
                .flat_map(|class| class.vehicles.iter().map(|entry| VehicleId(entry.vehicle)))
        })
        .collect();
    for (_, _, combo) in combos {
        for v in &combo.vehicles {
            match v {
                ComboVehicleRef::Code(code) => {
                    let _ = vehicle_ids.insert(VehicleId(*code));
                }
                ComboVehicleRef::Spec(spec) => {
                    let _ = vehicle_ids.insert(VehicleId(spec.vehicle));
                }
            }
        }
    }

    let referenced_vehicles: BTreeSet<String> =
        vehicle_ids.iter().map(ToString::to_string).collect();
    let missing_vehicles = if vehicle_ids.is_empty() {
        Vec::new()
    } else {
        let found: Vec<VehicleId> = core_models::vehicle::Entity::find()
            .select_only()
            .column(core_models::vehicle::Column::Id)
            .filter(core_models::vehicle::Column::Id.is_in(vehicle_ids))
            .into_tuple()
            .all(transaction)
            .await?;
        missing_from(&referenced_vehicles, found.iter().map(ToString::to_string))
    };

    ensure!(
        missing_tracks.is_empty() && missing_vehicles.is_empty(),
        "zinc catalogue names {} missing from the core catalogue; seed them, or run \
         `lfsplanet vehicles sync` for mods",
        join_non_empty(
            &[
                list("track", &missing_tracks),
                list("vehicle", &missing_vehicles),
            ],
            " and "
        ),
    );
    Ok(())
}

fn collect_desired_specs(
    source_classes: Option<&SourceClasses>,
    combos: &[(String, String, &ZincComboDefinition)],
) -> BTreeMap<SpecKey, ZincVehicleEntry> {
    let mut desired: BTreeMap<SpecKey, ZincVehicleEntry> = BTreeMap::new();
    let mut record = |entry: &ZincVehicleEntry| {
        let key = entry_spec_key(entry);
        let _ = desired.entry(key).or_insert_with(|| entry.clone());
    };

    if let Some(classes) = source_classes {
        for class in &classes.definition.classes {
            for entry in &class.vehicles {
                record(entry);
            }
        }
    }

    for (_, _, combo) in combos {
        for v in &combo.vehicles {
            match v {
                ComboVehicleRef::Spec(entry) => record(entry),
                ComboVehicleRef::Code(code) if combo.class.is_none() => {
                    record(&ZincVehicleEntry {
                        vehicle: *code,
                        h_mass: 0,
                        h_tres: 0,
                        tyres: crate::tyres::TyreChoices::default(),
                    });
                }
                ComboVehicleRef::Code(_) => {}
            }
        }
    }
    desired
}

/// Find-or-activate `zinc_vehicle` rows by mechanical spec `(vehicle_id, h_mass,
/// h_tres, tyres)`. When `classes` is supplied, unmatched active rows are marked
/// `active = false` (never hard-deleted).
async fn sync_vehicle_specs(
    transaction: &DatabaseTransaction,
    source_classes: Option<&SourceClasses>,
    combos: &[(String, String, &ZincComboDefinition)],
) -> anyhow::Result<(HashMap<SpecKey, i64>, bool)> {
    let desired = collect_desired_specs(source_classes, combos);

    let existing_rows = zinc_vehicle::Entity::find().all(transaction).await?;
    let mut existing_by_spec: HashMap<SpecKey, zinc_vehicle::Model> = existing_rows
        .into_iter()
        .map(|row| {
            let key = spec_key(row.vehicle_id, row.h_mass, row.h_tres, &row.tyres);
            (key, row)
        })
        .collect();

    let mut changed = false;
    let mut spec_ids: HashMap<SpecKey, i64> = existing_by_spec
        .iter()
        .map(|(k, v)| (k.clone(), v.id))
        .collect();
    let mut active_ids: HashSet<i64> = HashSet::new();

    for (key, entry) in desired {
        if let Some(existing) = existing_by_spec.remove(&key) {
            let _ = active_ids.insert(existing.id);
            let canonical_tyres = entry.tyres.canonical();
            if !existing.active || existing.tyres != canonical_tyres {
                let mut active = existing.into_active_model();
                active.active = Set(true);
                active.tyres = Set(canonical_tyres);
                let _ = active.update(transaction).await?;
                changed = true;
            }
        } else {
            let inserted = zinc_vehicle::Entity::insert(zinc_vehicle::ActiveModel {
                id: NotSet,
                vehicle_id: Set(VehicleId(entry.vehicle)),
                h_mass: Set(i16::from(entry.h_mass)),
                h_tres: Set(i16::from(entry.h_tres)),
                tyres: Set(entry.tyres.canonical()),
                active: Set(true),
            })
            .exec_with_returning(transaction)
            .await?;
            let _ = active_ids.insert(inserted.id);
            let _ = spec_ids.insert(key, inserted.id);
            changed = true;
        }
    }

    if source_classes.is_some() {
        for (_, row) in existing_by_spec {
            if row.active && !active_ids.contains(&row.id) {
                let mut active = row.into_active_model();
                active.active = Set(false);
                let _ = active.update(transaction).await?;
                changed = true;
            }
        }
    }

    Ok((spec_ids, changed))
}

struct ClassIndex {
    /// Lowercase class name -> canonical class name.
    canonical: HashMap<String, String>,
    /// `(lowercase class name, base LFS vehicle)` -> `zinc_vehicle.id`.
    member_by_code: HashMap<(String, Vehicle), i64>,
}

async fn load_class_index(
    transaction: &DatabaseTransaction,
    combos: &[(String, String, &ZincComboDefinition)],
) -> anyhow::Result<ClassIndex> {
    let class_rows = zinc_vehicle_class::Entity::find().all(transaction).await?;
    let canonical: HashMap<String, String> = class_rows
        .into_iter()
        .map(|row| (row.name.trim().to_lowercase(), row.name))
        .collect();

    let memberships = vehicle_class_vehicle::Entity::find()
        .all(transaction)
        .await?;
    let vehicles_by_id: HashMap<i64, Vehicle> = zinc_vehicle::Entity::find()
        .all(transaction)
        .await?
        .into_iter()
        .map(|v| (v.id, v.vehicle_id.0))
        .collect();
    let mut member_by_code: HashMap<(String, Vehicle), i64> = HashMap::new();
    for m in memberships {
        if let Some(&vehicle) = vehicles_by_id.get(&m.zinc_vehicle_id) {
            let _ = member_by_code.insert(
                (m.class_name.trim().to_lowercase(), vehicle),
                m.zinc_vehicle_id,
            );
        }
    }

    let mut missing_classes: BTreeSet<String> = BTreeSet::new();
    let mut missing_members: BTreeSet<String> = BTreeSet::new();

    for (_, _, combo) in combos {
        if let Some(class) = &combo.class {
            let trimmed = class.trim();
            let lower = trimmed.to_lowercase();
            if canonical.contains_key(&lower) {
                for v in &combo.vehicles {
                    if let ComboVehicleRef::Code(code) = v
                        && !member_by_code.contains_key(&(lower.clone(), *code))
                    {
                        let _ = missing_members.insert(format!("{trimmed}:{code}"));
                    }
                }
            } else {
                let _ = missing_classes.insert(trimmed.to_owned());
            }
        }
        for class in &combo.classes {
            let trimmed = class.trim();
            if !canonical.contains_key(&trimmed.to_lowercase()) {
                let _ = missing_classes.insert(trimmed.to_owned());
            }
        }
    }

    let missing_classes: Vec<String> = missing_classes.into_iter().collect();
    let missing_members: Vec<String> = missing_members.into_iter().collect();

    ensure!(
        missing_classes.is_empty() && missing_members.is_empty(),
        "zinc combos reference {} missing from ZINC's catalogue; seed assets/zinc/classes.yaml first",
        join_non_empty(
            &[
                list("zinc class", &missing_classes),
                list("class vehicle", &missing_members),
            ],
            ", "
        ),
    );

    Ok(ClassIndex {
        canonical,
        member_by_code,
    })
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

fn join_non_empty(parts: &[String], sep: &str) -> String {
    parts
        .iter()
        .filter(|s| !s.is_empty())
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(sep)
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
    definition: &ZincClassesDefinition,
) -> anyhow::Result<(bool, Vec<String>)> {
    let existing = zinc_vehicle_class::Entity::find()
        .all(transaction)
        .await?
        .into_iter()
        .map(|row| (row.name.clone(), row))
        .collect();

    let mut desired = BTreeMap::new();
    for (index, class) in definition.classes.iter().enumerate() {
        let name = class.name.trim().to_owned();
        let sort_order = i16::try_from(index).context("too many zinc vehicle classes")?;
        let model = zinc_vehicle_class::Model {
            name: name.clone(),
            description: class
                .description
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            sort_order,
        };
        let _ = desired.insert(name, model);
    }

    sync_rows(transaction, existing, desired).await
}

async fn sync_class_memberships(
    transaction: &DatabaseTransaction,
    definition: &ZincClassesDefinition,
    spec_ids: &HashMap<SpecKey, i64>,
) -> anyhow::Result<bool> {
    let existing: BTreeSet<(String, i64)> = vehicle_class_vehicle::Entity::find()
        .all(transaction)
        .await?
        .into_iter()
        .map(|row| (row.class_name, row.zinc_vehicle_id))
        .collect();

    let mut desired: BTreeSet<(String, i64)> = BTreeSet::new();
    for class in &definition.classes {
        let class_name = class.name.trim().to_owned();
        for entry in &class.vehicles {
            let key = entry_spec_key(entry);
            let zinc_vehicle_id = spec_ids[&key];
            let _ = desired.insert((class_name.clone(), zinc_vehicle_id));
        }
    }

    if existing == desired {
        return Ok(false);
    }

    for (class_name, zinc_vehicle_id) in existing.difference(&desired) {
        let _ = vehicle_class_vehicle::Entity::delete_by_id((class_name.clone(), *zinc_vehicle_id))
            .exec(transaction)
            .await?;
    }

    let to_insert: Vec<_> = desired
        .difference(&existing)
        .map(|(class_name, zinc_vehicle_id)| {
            vehicle_class_vehicle::Model {
                class_name: class_name.clone(),
                zinc_vehicle_id: *zinc_vehicle_id,
            }
            .into_active_model()
        })
        .collect();
    if !to_insert.is_empty() {
        let _ = vehicle_class_vehicle::Entity::insert_many(to_insert)
            .exec_without_returning(transaction)
            .await?;
    }

    Ok(true)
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
        author: definition.author.as_deref().map(|s| s.trim().to_owned()),
    };
    if existing.as_ref() == Some(&desired) {
        return Ok(false);
    }
    upsert_one(transaction, existing.is_some(), desired).await?;
    Ok(true)
}

fn resolve_combo_targets(
    definition: &ZincComboDefinition,
    class_index: &ClassIndex,
    spec_ids: &HashMap<SpecKey, i64>,
) -> (BTreeSet<String>, BTreeMap<i64, Option<String>>) {
    let mut desired_classes: BTreeSet<String> = BTreeSet::new();
    let mut desired_vehicles: BTreeMap<i64, Option<String>> = BTreeMap::new();

    if let Some(class_raw) = &definition.class {
        let lower = class_raw.trim().to_lowercase();
        let canonical = class_index.canonical[&lower].clone();
        if definition.vehicles.is_empty() {
            let _ = desired_classes.insert(canonical);
        } else {
            for v in &definition.vehicles {
                let zv_id = match v {
                    ComboVehicleRef::Code(code) => {
                        class_index.member_by_code[&(lower.clone(), *code)]
                    }
                    ComboVehicleRef::Spec(spec) => spec_ids[&entry_spec_key(spec)],
                };
                let _ = desired_vehicles.insert(zv_id, Some(canonical.clone()));
            }
        }
    } else {
        for class_raw in &definition.classes {
            let lower = class_raw.trim().to_lowercase();
            let _ = desired_classes.insert(class_index.canonical[&lower].clone());
        }
        for v in &definition.vehicles {
            let zv_id = match v {
                ComboVehicleRef::Code(code) => {
                    let key = spec_key(
                        VehicleId(*code),
                        0,
                        0,
                        &crate::tyres::TyreChoices::default(),
                    );
                    spec_ids[&key]
                }
                ComboVehicleRef::Spec(spec) => spec_ids[&entry_spec_key(spec)],
            };
            let _ = desired_vehicles.insert(zv_id, None);
        }
    }

    (desired_classes, desired_vehicles)
}

async fn apply_combo(
    transaction: &DatabaseTransaction,
    id: &str,
    track_id: &str,
    definition: &ZincComboDefinition,
    class_index: &ClassIndex,
    spec_ids: &HashMap<SpecKey, i64>,
) -> anyhow::Result<bool> {
    let existing = combo::Entity::find_by_id(id).one(transaction).await?;
    let existing_classes: BTreeSet<String> = combo_class::Entity::find()
        .select_only()
        .column(combo_class::Column::ClassName)
        .filter(combo_class::Column::ComboId.eq(id))
        .into_tuple::<String>()
        .all(transaction)
        .await?
        .into_iter()
        .collect();
    let existing_vehicles: BTreeMap<i64, Option<String>> = combo_vehicle::Entity::find()
        .filter(combo_vehicle::Column::ComboId.eq(id))
        .all(transaction)
        .await?
        .into_iter()
        .map(|row| (row.zinc_vehicle_id, row.class_name))
        .collect();

    let (kind, count) = definition.length.to_columns();
    let races = i32::try_from(definition.races)
        .with_context(|| format!("races for combo {id} exceeds i32::MAX"))?;
    let min_players = definition
        .min_players
        .map(|value| {
            i16::try_from(value)
                .with_context(|| format!("min_players for combo {id} exceeds i16::MAX"))
        })
        .transpose()?;
    let desired = combo::Model {
        id: id.to_owned(),
        zinc_track_id: track_id.to_owned(),
        race_length_kind: kind.to_owned(),
        race_length: count,
        wind: i16::from(definition.wind),
        start_order: definition.start.as_str().to_owned(),
        must_pit: definition.must_pit,
        races,
        times: serde_json::to_value(&definition.times)?,
        safety_mode: definition.safety,
        min_players,
        enabled: definition.enabled,
        weight: definition.weight,
    };

    let (desired_classes, desired_vehicles) =
        resolve_combo_targets(definition, class_index, spec_ids);

    let combo_changed = existing.as_ref() != Some(&desired);
    let classes_changed = existing_classes != desired_classes;
    let vehicles_changed = existing_vehicles != desired_vehicles;
    if !combo_changed && !classes_changed && !vehicles_changed {
        return Ok(false);
    }

    if combo_changed {
        upsert_one(transaction, existing.is_some(), desired).await?;
    }

    if classes_changed {
        let _ = combo_class::Entity::delete_many()
            .filter(combo_class::Column::ComboId.eq(id))
            .exec(transaction)
            .await?;
        if !desired_classes.is_empty() {
            let rows = desired_classes.into_iter().map(|class_name| {
                combo_class::Model {
                    combo_id: id.to_owned(),
                    class_name,
                }
                .into_active_model()
            });
            let _ = combo_class::Entity::insert_many(rows)
                .exec_without_returning(transaction)
                .await?;
        }
    }

    if vehicles_changed {
        let _ = combo_vehicle::Entity::delete_many()
            .filter(combo_vehicle::Column::ComboId.eq(id))
            .exec(transaction)
            .await?;
        if !desired_vehicles.is_empty() {
            let rows = desired_vehicles
                .into_iter()
                .map(|(zinc_vehicle_id, class_name)| {
                    combo_vehicle::Model {
                        combo_id: id.to_owned(),
                        zinc_vehicle_id,
                        class_name,
                    }
                    .into_active_model()
                });
            let _ = combo_vehicle::Entity::insert_many(rows)
                .exec_without_returning(transaction)
                .await?;
        }
    }

    Ok(true)
}

/// Apply `ZincEvent` catalogue documents inside the caller's catalogue transaction.
///
/// Updates metadata (`name`, `scheduled_at`, `config`) while preserving live
/// runtime state (`active`, `started_at`, `ends_at`, `finished_at`). Also
/// backfills unrestricted `zinc_vehicle` rows for standalone event vehicles and
/// materializes allowed vehicles into `zinc_event_vehicle`.
pub async fn apply_events(
    transaction: &DatabaseTransaction,
    events: &[SourceEvent],
) -> anyhow::Result<Vec<String>> {
    if events.is_empty() {
        return Ok(Vec::new());
    }
    let zinc_tracks: HashSet<String> = zinc_track::Entity::find()
        .select_only()
        .column(zinc_track::Column::Id)
        .into_tuple::<String>()
        .all(transaction)
        .await?
        .into_iter()
        .collect();
    let canonical_classes: HashMap<String, String> = zinc_vehicle_class::Entity::find()
        .select_only()
        .column(zinc_vehicle_class::Column::Name)
        .into_tuple::<String>()
        .all(transaction)
        .await?
        .into_iter()
        .map(|name| (name.to_lowercase(), name))
        .collect();
    let core_vehicles: HashSet<VehicleId> = core_models::vehicle::Entity::find()
        .select_only()
        .column(core_models::vehicle::Column::Id)
        .into_tuple::<VehicleId>()
        .all(transaction)
        .await?
        .into_iter()
        .collect();

    let mut standalone_vehicles: HashSet<VehicleId> = HashSet::new();
    for SourceEvent { source, definition } in events {
        match &definition.config {
            crate::models::EventConfig::Endurance {
                track,
                classes,
                vehicles,
                ..
            } => {
                let track_slug = track.trim();
                ensure!(
                    zinc_tracks.contains(track_slug),
                    "zinc event in {} references unknown zinc_track '{track_slug}'; seed assets/zinc/tracks/*.yaml first",
                    source.display()
                );
                for class_name in classes {
                    let lower = class_name.trim().to_lowercase();
                    ensure!(
                        canonical_classes.contains_key(&lower),
                        "zinc event in {} references unknown zinc vehicle class '{}'",
                        source.display(),
                        class_name.trim()
                    );
                }
                for &vehicle in vehicles {
                    ensure!(
                        core_vehicles.contains(&VehicleId(vehicle)),
                        "zinc event in {} references unknown vehicle '{vehicle}'",
                        source.display()
                    );
                    if classes.is_empty() {
                        let _ = standalone_vehicles.insert(VehicleId(vehicle));
                    }
                }
            }
        }
    }

    let unrestricted_ids =
        ensure_unrestricted_event_vehicles(transaction, &standalone_vehicles).await?;

    let vehicle_code_by_id: HashMap<i64, Vehicle> = zinc_vehicle::Entity::find()
        .all(transaction)
        .await?
        .into_iter()
        .map(|row| (row.id, row.vehicle_id.0))
        .collect();
    let mut class_members: HashMap<String, Vec<(i64, Vehicle)>> = HashMap::new();
    for row in vehicle_class_vehicle::Entity::find()
        .all(transaction)
        .await?
    {
        if let Some(&code) = vehicle_code_by_id.get(&row.zinc_vehicle_id) {
            class_members
                .entry(row.class_name)
                .or_default()
                .push((row.zinc_vehicle_id, code));
        }
    }

    let mut changed = Vec::new();
    for SourceEvent { source, definition } in events {
        let id = definition.resolved_id(source)?;
        if apply_event(
            transaction,
            &id,
            definition,
            &canonical_classes,
            &class_members,
            &unrestricted_ids,
        )
        .await?
        {
            changed.push(id);
        }
    }
    Ok(changed)
}

async fn ensure_unrestricted_event_vehicles(
    transaction: &DatabaseTransaction,
    vehicles: &HashSet<VehicleId>,
) -> anyhow::Result<HashMap<Vehicle, i64>> {
    if vehicles.is_empty() {
        return Ok(HashMap::new());
    }
    let existing: HashMap<VehicleId, zinc_vehicle::Model> = zinc_vehicle::Entity::find()
        .filter(zinc_vehicle::Column::VehicleId.is_in(vehicles.iter().copied()))
        .all(transaction)
        .await?
        .into_iter()
        .filter(|row| row.h_mass == 0 && row.h_tres == 0 && row.tyres.is_empty())
        .map(|row| (row.vehicle_id, row))
        .collect();

    let mut ids = HashMap::with_capacity(vehicles.len());
    for &vehicle_id in vehicles {
        let id = if let Some(row) = existing.get(&vehicle_id) {
            if !row.active {
                let mut active = row.clone().into_active_model();
                active.active = Set(true);
                let _ = active.update(transaction).await?;
            }
            row.id
        } else {
            zinc_vehicle::Entity::insert(zinc_vehicle::ActiveModel {
                id: NotSet,
                vehicle_id: Set(vehicle_id),
                h_mass: Set(0),
                h_tres: Set(0),
                tyres: Set(crate::tyres::TyreChoices::default()),
                active: Set(true),
            })
            .exec_with_returning(transaction)
            .await?
            .id
        };
        let _ = ids.insert(vehicle_id.0, id);
    }
    Ok(ids)
}

async fn apply_event(
    transaction: &DatabaseTransaction,
    id: &str,
    definition: &ZincEventDefinition,
    canonical_classes: &HashMap<String, String>,
    class_members: &HashMap<String, Vec<(i64, Vehicle)>>,
    unrestricted_ids: &HashMap<Vehicle, i64>,
) -> anyhow::Result<bool> {
    let name = definition.name.trim().to_owned();
    let normalized = definition.config.normalized();
    let config = serde_json::to_value(&normalized)?;
    let scheduled_at = definition.scheduled_at;

    let mut changed = false;
    if let Some(existing) = zinc_event::Entity::find_by_id(id).one(transaction).await? {
        if existing.name != name
            || existing.config != config
            || existing.scheduled_at != scheduled_at
        {
            let mut active: zinc_event::ActiveModel = existing.into();
            active.name = Set(name);
            active.config = Set(config);
            active.scheduled_at = Set(scheduled_at);
            let _ = active.update(transaction).await?;
            changed = true;
        }
    } else {
        let _ = zinc_event::Entity::insert(zinc_event::ActiveModel {
            id: Set(id.to_owned()),
            name: Set(name),
            config: Set(config),
            active: Set(false),
            scheduled_at: Set(scheduled_at),
            started_at: Set(None),
            ends_at: Set(None),
            finished_at: Set(None),
        })
        .exec(transaction)
        .await?;
        changed = true;
    }

    let mut desired_vehicles: BTreeMap<i64, Option<String>> = BTreeMap::new();
    match &normalized {
        crate::models::EventConfig::Endurance {
            classes, vehicles, ..
        } => {
            if classes.is_empty() {
                for &vehicle in vehicles {
                    if let Some(&zv_id) = unrestricted_ids.get(&vehicle) {
                        let _ = desired_vehicles.insert(zv_id, None);
                    }
                }
            } else {
                let filter: HashSet<Vehicle> = vehicles.iter().copied().collect();
                for class_raw in classes {
                    let canonical = &canonical_classes[&class_raw.to_lowercase()];
                    if let Some(members) = class_members.get(canonical) {
                        for &(zv_id, code) in members {
                            if filter.is_empty() || filter.contains(&code) {
                                let _ = desired_vehicles.insert(zv_id, Some(canonical.clone()));
                            }
                        }
                    }
                }
            }
        }
    }

    let existing_vehicles: BTreeMap<i64, Option<String>> = event_vehicle::Entity::find()
        .filter(event_vehicle::Column::EventId.eq(id))
        .all(transaction)
        .await?
        .into_iter()
        .map(|row| (row.zinc_vehicle_id, row.class_name))
        .collect();

    if existing_vehicles != desired_vehicles {
        let _ = event_vehicle::Entity::delete_many()
            .filter(event_vehicle::Column::EventId.eq(id))
            .exec(transaction)
            .await?;
        if !desired_vehicles.is_empty() {
            let _ = event_vehicle::Entity::insert_many(desired_vehicles.into_iter().map(
                |(zinc_vehicle_id, class_name)| event_vehicle::ActiveModel {
                    event_id: Set(id.to_owned()),
                    zinc_vehicle_id: Set(zinc_vehicle_id),
                    class_name: Set(class_name),
                },
            ))
            .exec(transaction)
            .await?;
        }
        changed = true;
    }

    Ok(changed)
}
