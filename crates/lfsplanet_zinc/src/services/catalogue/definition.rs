use std::{collections::HashSet, path::Path};

use anyhow::{Context, anyhow, ensure};
use insim::core::{track::Track, vehicle::Vehicle};
use insim_extra::director::Handicap;
use serde::{Deserialize, Serialize};

use super::{SourceClasses, SourceEvent, SourceTrack};
use crate::{
    combo_config::{StartSetting, TimeSetting},
    models::EventConfig,
    race_length::RaceLength,
    safety::SafetyMode,
};

/// ZINC's vehicle classes catalogue, tagged `kind: ZincClasses`.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ZincClassesDefinition {
    pub classes: Vec<ZincVehicleClassEntry>,
}

/// One ZINC vehicle class (e.g. `Beginner`, `TB3`, `TBO`, `GT2`).
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ZincVehicleClassEntry {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub vehicles: Vec<ZincVehicleEntry>,
}

/// One ZINC vehicle mechanical specification.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ZincVehicleEntry {
    pub vehicle: Vehicle,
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
}

impl ZincVehicleEntry {
    fn validate(&self) -> anyhow::Result<()> {
        let code = self.vehicle.to_string();
        self.tyres
            .validate()
            .with_context(|| format!("tyres for {code}"))?;
        ensure!(
            self.h_mass <= Handicap::MAX_MASS,
            "h_mass for {code} must be between 0 and {} kg, got {}",
            Handicap::MAX_MASS,
            self.h_mass
        );
        ensure!(
            self.h_tres <= Handicap::MAX_INTAKE_RESTRICTION,
            "h_tres for {code} must be between 0 and {}%, got {}",
            Handicap::MAX_INTAKE_RESTRICTION,
            self.h_tres
        );
        Ok(())
    }
}

/// A vehicle reference inside a combo definition: either a bare LFS vehicle
/// code (resolved against `class` when set, or as an unrestricted inline
/// vehicle otherwise) or an explicit inline [`ZincVehicleEntry`] spec.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(untagged)]
pub enum ComboVehicleRef {
    Code(Vehicle),
    Spec(ZincVehicleEntry),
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
    /// Combos that run on this circuit.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub combos: Vec<ZincComboDefinition>,
}

impl ZincTrackDefinition {
    pub(super) fn resolved_id(&self, source: &Path) -> anyhow::Result<String> {
        resolve_slug(self.id.as_deref(), source)
    }
}

/// One combo declared directly on a [`ZincTrackDefinition`].
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ZincComboDefinition {
    /// Slug identifier; defaults to `<track-id>-<class-slug>` for single-class
    /// combos without a `vehicles` subset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub length: RaceLength,
    /// Wind strength: 0 for none.
    #[serde(default)]
    pub wind: u8,
    #[serde(default)]
    pub start: StartSetting,
    /// Whether drivers must make a pit stop.
    #[serde(default)]
    pub must_pit: bool,
    /// Shorthand for a single class (either full class, or filtered by `vehicles`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    /// Multiple classes for multi-class combos. Cannot be combined with `class`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub classes: Vec<String>,
    /// Explicit vehicles: when `class` is set, base LFS codes select a subset of
    /// that class; otherwise entries are inline vehicle specs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vehicles: Vec<ComboVehicleRef>,
    /// Curated times of day that work well for this combo; one is picked at
    /// random each visit.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub times: Vec<TimeSetting>,
    /// Safety rating policy for races on this combo (`standard`, `relaxed`, or
    /// `suspended`).
    #[serde(default)]
    pub safety: SafetyMode,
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
    pub(super) fn resolved_id(&self, track_id: &str) -> anyhow::Result<String> {
        if let Some(id) = &self.id {
            return Ok(id.clone());
        }
        if let Some(class) = &self.class
            && self.vehicles.is_empty()
        {
            return Ok(format!("{track_id}-{}", slugify_class(class)));
        }
        Err(anyhow!(
            "combo on track {track_id} requires an explicit `id` unless it is a single full class"
        ))
    }

    pub(super) fn validate(&self, track_id: &str) -> anyhow::Result<String> {
        let id = self.resolved_id(track_id)?;
        ensure!(
            is_valid_slug(&id),
            "combo id {id:?} must contain 1 to 80 lowercase letters, digits or hyphens"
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
        for time in &self.times {
            time.validate()?;
        }
        if let Some(min_players) = self.min_players {
            ensure!(min_players >= 1, "min_players must be at least 1");
            ensure!(
                i16::try_from(min_players).is_ok(),
                "min_players exceeds i16::MAX"
            );
        }
        ensure!(
            self.class.is_none() || self.classes.is_empty(),
            "combo {id} cannot specify both `class` and `classes`"
        );
        if let Some(class) = &self.class {
            ensure!(!class.trim().is_empty(), "class name must not be empty");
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
        let mut seen_codes = HashSet::new();
        for vehicle in &self.vehicles {
            match vehicle {
                ComboVehicleRef::Code(code) => {
                    ensure!(
                        seen_codes.insert(*code),
                        "duplicate vehicle {code} in combo"
                    );
                }
                ComboVehicleRef::Spec(spec) => {
                    spec.validate()?;
                }
            }
        }
        Ok(id)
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

fn slugify_class(name: &str) -> String {
    let mut slug = String::new();
    let mut prev_hyphen = true;
    for ch in name.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_hyphen = false;
        } else if !prev_hyphen {
            slug.push('-');
            prev_hyphen = true;
        }
    }
    while slug.ends_with('-') {
        let _ = slug.pop();
    }
    slug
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

impl ZincClassesDefinition {
    fn validate(&self, source: &Path) -> anyhow::Result<()> {
        let check = || -> anyhow::Result<()> {
            ensure!(
                !self.classes.is_empty(),
                "classes list is empty: add at least one vehicle class"
            );
            ensure!(
                i16::try_from(self.classes.len()).is_ok(),
                "too many zinc vehicle classes"
            );
            let mut seen_classes = HashSet::new();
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
                let mut seen_in_class = HashSet::new();
                for entry in &class.vehicles {
                    entry.validate()?;
                    ensure!(
                        seen_in_class.insert(entry.vehicle),
                        "duplicate vehicle {} in zinc class {class_name:?}",
                        entry.vehicle
                    );
                }
            }
            Ok(())
        };
        check().with_context(|| format!("invalid zinc classes in {}", source.display()))
    }
}

impl ZincTrackDefinition {
    fn validate(&self, source: &Path) -> anyhow::Result<(String, Vec<String>)> {
        let check = || -> anyhow::Result<(String, Vec<String>)> {
            let id = self.resolved_id(source)?;
            ensure!(
                is_valid_slug(&id),
                "track id {id:?} must contain 1 to 80 lowercase letters, digits or hyphens"
            );
            if let Some(author) = &self.author {
                ensure!(!author.trim().is_empty(), "author must not be blank");
            }
            let mut combo_ids = Vec::with_capacity(self.combos.len());
            for entry in &self.combos {
                combo_ids.push(entry.validate(&id)?);
            }
            Ok((id, combo_ids))
        };
        check().with_context(|| format!("invalid zinc track in {}", source.display()))
    }
}

/// Validate parsed ZINC catalogue documents and reject duplicates.
pub fn validate(classes: &[SourceClasses], tracks: &[SourceTrack]) -> anyhow::Result<()> {
    ensure!(
        classes.len() <= 1,
        "at most one ZincClasses document may be supplied in a seed batch"
    );
    for SourceClasses { source, definition } in classes {
        definition.validate(source)?;
    }
    let mut track_ids = HashSet::new();
    let mut combo_ids = HashSet::new();
    for SourceTrack { source, definition } in tracks {
        let (track_id, track_combo_ids) = definition.validate(source)?;
        ensure!(
            track_ids.insert(track_id.clone()),
            "duplicate zinc track {track_id} in {}",
            source.display()
        );
        for combo_id in track_combo_ids {
            ensure!(
                combo_ids.insert(combo_id.clone()),
                "duplicate zinc combo {combo_id} in {}",
                source.display()
            );
        }
    }
    Ok(())
}

/// One ZINC special event definition, tagged `kind: ZincEvent`.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ZincEventDefinition {
    /// Slug identifier; defaults to the file stem (e.g. `24h-kyoto`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Human-readable event name shown in-game and on the site.
    pub name: String,
    /// Advertised planned start timestamp (RFC 3339), shown on the site before
    /// an admin starts the event in-game.
    #[serde(
        default,
        with = "time::serde::rfc3339::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub scheduled_at: Option<time::OffsetDateTime>,
    /// Format-specific event configuration (tagged by `format`).
    #[serde(flatten)]
    pub config: EventConfig,
}

impl ZincEventDefinition {
    pub(super) fn resolved_id(&self, source: &Path) -> anyhow::Result<String> {
        resolve_slug(self.id.as_deref(), source)
    }

    fn validate(&self, source: &Path) -> anyhow::Result<String> {
        let check = || -> anyhow::Result<String> {
            let id = self.resolved_id(source)?;
            ensure!(
                is_valid_slug(&id),
                "event id {id:?} must contain 1 to 80 lowercase letters, digits or hyphens"
            );
            ensure!(!self.name.trim().is_empty(), "event name must not be blank");
            match &self.config {
                EventConfig::Endurance {
                    track,
                    hours,
                    classes,
                    vehicles,
                    time,
                    ..
                } => {
                    ensure!(
                        is_valid_slug(track.trim()),
                        "event track {track:?} must be a valid zinc track slug"
                    );
                    if let Some(time) = time {
                        time.validate()?;
                    }
                    ensure!(
                        (1..=48).contains(hours),
                        "event hours must be between 1 and 48, got {hours}"
                    );
                    ensure!(
                        !classes.is_empty() || !vehicles.is_empty(),
                        "event must specify 'classes' or 'vehicles'"
                    );
                    for c in classes {
                        ensure!(!c.trim().is_empty(), "event class name must not be blank");
                    }
                }
            }
            Ok(id)
        };
        check().with_context(|| format!("invalid zinc event in {}", source.display()))
    }
}

/// Validate parsed `ZincEvent` catalogue documents and reject duplicate ids.
pub fn validate_events(events: &[SourceEvent]) -> anyhow::Result<()> {
    let mut ids = HashSet::new();
    for SourceEvent { source, definition } in events {
        let id = definition.validate(source)?;
        ensure!(
            ids.insert(id.clone()),
            "duplicate zinc event {id} in {}",
            source.display()
        );
    }
    Ok(())
}
