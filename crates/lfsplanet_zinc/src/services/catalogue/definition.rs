use std::{collections::HashSet, path::Path};

use anyhow::{Context, anyhow, ensure};
use insim::core::{track::Track, vehicle::Vehicle};
use insim_extra::kitcar::director::Handicap;
use serde::{Deserialize, Serialize};

use super::{SourceCombo, SourceTrack, SourceVehicles};
use crate::{
    combo_config::{StartSetting, TimeSetting},
    race_length::RaceLength,
    safety::{SafetyMode, f64_to_hundredths},
};

/// ZINC's licence ladder, tagged `kind: ZincVehicles`.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ZincVehiclesDefinition {
    pub classes: Vec<ZincVehicleClassEntry>,
}

/// One vehicle class on ZINC's licence ladder (e.g. `Starter`, `TB3`, `TBO`, `GT2`).
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ZincVehicleClassEntry {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub vehicles: Vec<ZincVehicleEntry>,
}

/// One vehicle on ZINC's licence ladder.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ZincVehicleEntry {
    /// Slug identifier; defaults to lowercase `vehicle` (e.g. `uf1`, `1dff72`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub vehicle: Vehicle,
    /// Optional display name override (e.g. "LX3"). Falls back to the core
    /// vehicle's name when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default)]
    pub points_required: u32,
    /// Added mass handicap in kg (`0..=200`).
    #[serde(default)]
    pub h_mass: u8,
    /// Intake restriction handicap in percent (`0..=50`).
    #[serde(default)]
    pub h_tres: u8,
    /// Permitted compounds on every wheel; omitted/empty allows any compound.
    /// Uses InSim names, e.g. `[R2, R3]` or `[RoadSuper]`.
    #[serde(default, skip_serializing_if = "crate::tyres::TyreChoices::is_empty")]
    pub tyres: crate::tyres::TyreChoices,
    /// Optional minimum safety rating (`0.00..=4.99`) required to drive this
    /// vehicle, enforced on each join request alongside points and handicaps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_safety_rating: Option<f64>,
}

impl ZincVehicleEntry {
    pub(super) fn resolved_id(&self) -> String {
        self.id
            .clone()
            .unwrap_or_else(|| self.vehicle.to_string().to_lowercase())
    }
}

/// One distinct circuit ZINC races on, tagged `kind: ZincTrack`.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ZincTrackDefinition {
    /// Slug identifier; defaults to the file stem (e.g. `bl1`, `park-life-circuit`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub track: Track,
    /// Shown to players in place of the core track name (useful for layouts).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// A layout saved on the server, loaded with `/axload`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<String>,
    /// Optional layout/circuit author for attribution.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// Curated times of day that work well on this circuit; one is picked at
    /// random each visit unless overridden on a combo.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub times: Vec<TimeSetting>,
    /// Default safety rating policy for races on this circuit (`standard`,
    /// `relaxed`, or `suspended`).
    #[serde(default)]
    pub safety: SafetyMode,
}

impl ZincTrackDefinition {
    pub(super) fn resolved_id(&self, source: &Path) -> anyhow::Result<String> {
        resolve_slug(self.id.as_deref(), source)
    }
}

/// One entry in ZINC's rotation, tagged `kind: ZincCombo`.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ZincComboDefinition {
    /// Slug identifier; defaults to the file stem.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// References a `zinc_track.id`.
    pub track: String,
    pub length: RaceLength,
    /// Wind strength: 0 for none.
    #[serde(default)]
    pub wind: u8,
    #[serde(default)]
    pub start: StartSetting,
    /// Whether drivers must make a pit stop.
    #[serde(default)]
    pub must_pit: bool,
    /// Individual `zinc_vehicle` ids allowed on this combo. Can be combined
    /// with `classes`; leaving both empty allows every car, mods included.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vehicles: Vec<String>,
    /// Vehicle class names (matching `zinc_vehicle.class`) expanded into the
    /// combo's allowed vehicles. Can be combined with `vehicles`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub classes: Vec<String>,
    /// Optional override of the `zinc_track`'s times of day.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub times: Option<Vec<TimeSetting>>,
    /// Optional override of the `zinc_track`'s safety rating policy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub safety: Option<SafetyMode>,
    /// Optional minimum safety rating (`0.00..=4.99`) enforced on join for this combo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_safety_rating: Option<f64>,
    /// Optional minimum connected player count required for automatic rotation.
    /// Omitted means no minimum; manual `!rotate <id>` always bypasses it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_players: Option<u16>,
    /// Races before the next combo comes up.
    #[serde(default = "one")]
    pub races: u32,
    /// Disabled combos stay in the table but are skipped by the rotation.
    #[serde(default = "enabled")]
    pub enabled: bool,
    /// Relative rotation weight (`>= 0.0`). Defaults to `1.0`; `0.0` keeps the
    /// combo available for manual `!rotate <id>` while excluding it from
    /// automatic rotation.
    #[serde(default = "default_weight")]
    pub weight: f64,
}

impl ZincComboDefinition {
    pub(super) fn resolved_id(&self, source: &Path) -> anyhow::Result<String> {
        resolve_slug(self.id.as_deref(), source)
    }
}

fn one() -> u32 {
    1
}

fn enabled() -> bool {
    true
}

fn default_weight() -> f64 {
    1.0
}

fn is_valid_slug(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 80
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn resolve_slug(explicit: Option<&str>, source: &Path) -> anyhow::Result<String> {
    if let Some(id) = explicit {
        return Ok(id.to_owned());
    }
    let stem = source
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| anyhow!("cannot derive slug from {}", source.display()))?;
    Ok(stem.to_owned())
}

impl ZincVehiclesDefinition {
    fn validate(&self, source: &Path) -> anyhow::Result<()> {
        let check = || -> anyhow::Result<()> {
            ensure!(
                !self.classes.is_empty(),
                "classes list is empty: add at least one class with a starter vehicle"
            );
            ensure!(
                i16::try_from(self.classes.len()).is_ok(),
                "too many zinc vehicle classes"
            );
            let mut seen_classes = HashSet::new();
            let mut seen_vehicles = HashSet::new();
            let mut has_starter = false;
            for class in &self.classes {
                let class_name = class.name.trim();
                ensure!(
                    !class_name.is_empty(),
                    "zinc vehicle class name must not be empty"
                );
                ensure!(
                    seen_classes.insert(class_name.to_lowercase()),
                    "duplicate zinc vehicle class {class_name:?}"
                );
                ensure!(
                    !class.vehicles.is_empty(),
                    "zinc vehicle class {class_name:?} must list at least one vehicle"
                );
                for entry in &class.vehicles {
                    let id = entry.resolved_id();
                    entry
                        .tyres
                        .validate()
                        .with_context(|| format!("tyres for {id}"))?;
                    ensure!(
                        is_valid_slug(&id),
                        "zinc vehicle id {id:?} must contain 1 to 80 lowercase letters, digits or hyphens"
                    );
                    ensure!(
                        i32::try_from(entry.points_required).is_ok(),
                        "points_required for {id} exceeds i32::MAX"
                    );
                    ensure!(
                        entry.h_mass <= Handicap::MAX_MASS,
                        "h_mass for {id} must be between 0 and {} kg, got {}",
                        Handicap::MAX_MASS,
                        entry.h_mass
                    );
                    ensure!(
                        entry.h_tres <= Handicap::MAX_INTAKE_RESTRICTION,
                        "h_tres for {id} must be between 0 and {}%, got {}",
                        Handicap::MAX_INTAKE_RESTRICTION,
                        entry.h_tres
                    );
                    if let Some(min_sr) = entry.min_safety_rating {
                        let _ = f64_to_hundredths(min_sr)
                            .map_err(|err| anyhow!("min_safety_rating for {id}: {err}"))?;
                    }
                    ensure!(
                        seen_vehicles.insert(id.clone()),
                        "duplicate zinc vehicle {id} in zinc vehicles"
                    );
                    if entry.points_required == 0 {
                        has_starter = true;
                    }
                }
            }
            ensure!(
                has_starter,
                "zinc vehicles needs at least one starter vehicle with points_required: 0"
            );
            Ok(())
        };
        check().with_context(|| format!("invalid zinc vehicles in {}", source.display()))
    }
}

impl ZincTrackDefinition {
    fn validate(&self, source: &Path) -> anyhow::Result<String> {
        let check = || -> anyhow::Result<String> {
            let id = self.resolved_id(source)?;
            ensure!(
                is_valid_slug(&id),
                "track id {id:?} must contain 1 to 80 lowercase letters, digits or hyphens"
            );
            if let Some(author) = &self.author {
                ensure!(!author.trim().is_empty(), "author must not be blank");
            }
            for time in &self.times {
                time.validate()?;
            }
            Ok(id)
        };
        check().with_context(|| format!("invalid zinc track in {}", source.display()))
    }
}

impl ZincComboDefinition {
    fn validate(&self, source: &Path) -> anyhow::Result<String> {
        let check = || -> anyhow::Result<String> {
            let id = self.resolved_id(source)?;
            ensure!(
                is_valid_slug(&id),
                "combo id {id:?} must contain 1 to 80 lowercase letters, digits or hyphens"
            );
            ensure!(
                is_valid_slug(&self.track),
                "combo track reference {:?} must be a valid zinc_track slug",
                self.track
            );
            ensure!(
                self.length.is_representable(),
                "LFS can't run a race of {:?}: use 1 to 99 laps, tens of laps up to 1000, or 1 to 48 hours",
                self.length
            );
            ensure!(self.races > 0, "races must be at least 1");
            ensure!(i32::try_from(self.races).is_ok(), "races exceeds i32::MAX");
            ensure!(
                self.weight.is_finite() && self.weight >= 0.0,
                "weight must be a finite number >= 0.0"
            );
            if let Some(times) = &self.times {
                for time in times {
                    time.validate()?;
                }
            }
            if let Some(min_sr) = self.min_safety_rating {
                let _ =
                    f64_to_hundredths(min_sr).map_err(|err| anyhow!("min_safety_rating: {err}"))?;
            }
            if let Some(min_players) = self.min_players {
                ensure!(min_players >= 1, "min_players must be at least 1");
                ensure!(
                    i16::try_from(min_players).is_ok(),
                    "min_players exceeds i16::MAX"
                );
            }
            let mut seen_vehicles = HashSet::new();
            for vehicle in &self.vehicles {
                let normalized = vehicle.to_lowercase();
                ensure!(
                    is_valid_slug(&normalized),
                    "vehicle reference {vehicle:?} must be a valid zinc_vehicle slug"
                );
                ensure!(
                    seen_vehicles.insert(normalized.clone()),
                    "duplicate vehicle {normalized} in combo"
                );
            }
            let mut seen_classes = HashSet::new();
            for class in &self.classes {
                let name = class.trim();
                ensure!(!name.is_empty(), "class name must not be empty");
                ensure!(
                    seen_classes.insert(name.to_lowercase()),
                    "duplicate class {name:?} in combo"
                );
            }
            Ok(id)
        };
        check().with_context(|| format!("invalid zinc combo in {}", source.display()))
    }
}

/// Validate parsed ZINC catalogue documents and reject duplicates.
pub fn validate(
    vehicles: &[SourceVehicles],
    tracks: &[SourceTrack],
    combos: &[SourceCombo],
) -> anyhow::Result<()> {
    ensure!(
        vehicles.len() <= 1,
        "at most one ZincVehicles document may be supplied in a seed batch"
    );
    for SourceVehicles { source, definition } in vehicles {
        definition.validate(source)?;
    }
    let mut track_ids = HashSet::new();
    for SourceTrack { source, definition } in tracks {
        let id = definition.validate(source)?;
        ensure!(
            track_ids.insert(id.clone()),
            "duplicate zinc track {id} in {}",
            source.display()
        );
    }
    let mut combo_ids = HashSet::new();
    for SourceCombo { source, definition } in combos {
        let id = definition.validate(source)?;
        ensure!(
            combo_ids.insert(id.clone()),
            "duplicate zinc combo {id} in {}",
            source.display()
        );
    }
    Ok(())
}
