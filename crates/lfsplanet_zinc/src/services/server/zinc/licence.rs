//! Per-driver in-game totals and combo vehicle metadata helpers.

use std::fmt;

use insim::core::vehicle::Vehicle;
use insim_extra::director::Handicap;

use crate::{models::vehicle as zinc_vehicle, safety::SAFETY_NEUTRAL};

/// Maximum payload length for an LFS `IS_MTC` chat packet.
pub(in crate::services::server) const MTC_MAX_BYTES: usize = 127;

/// Fallback class name for vehicles without a configured class.
pub(super) const OTHER_VEHICLES_CLASS: &str = "Other vehicles";

fn floor_char_boundary(text: &str, max_bytes: usize) -> usize {
    let mut end = max_bytes.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    end
}

/// Fit optional detail on one chat line without cutting a UTF-8 character.
pub(crate) fn fit_chat(mut text: String, max_bytes: usize) -> String {
    if text.len() > max_bytes {
        let end = floor_char_boundary(&text, max_bytes.saturating_sub(3));
        text.truncate(end);
        text.push_str(&"..."[..max_bytes.min(3)]);
    }
    text
}

/// One configured ZINC vehicle variant on a combo: a base LFS vehicle plus its
/// ZINC performance handicap (ballast / intake restriction) and tyre choices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VehicleEntry {
    pub(crate) vehicle: Vehicle,
    pub(crate) name: Option<String>,
    pub(crate) class: Option<String>,
    pub(crate) handicap: Handicap,
    pub(crate) tyres: crate::tyres::TyreChoices,
}

impl VehicleEntry {
    #[cfg(test)]
    pub(crate) fn unrestricted(vehicle: Vehicle) -> Self {
        Self {
            vehicle,
            name: None,
            class: None,
            handicap: Handicap::default(),
            tyres: crate::tyres::TyreChoices::default(),
        }
    }

    /// True if running `actual` satisfies this entry's minimum restrictions.
    pub(crate) fn satisfied_by(&self, actual: Handicap) -> bool {
        actual.mass >= self.handicap.mass
            && actual.intake_restriction >= self.handicap.intake_restriction
    }
}

impl fmt::Display for VehicleEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = zinc_vehicle::vehicle_label(self.vehicle, self.name.as_deref());
        match format_handicap(self.handicap) {
            Some(label) => write!(f, "{name} ({label})"),
            None => write!(f, "{name}"),
        }
    }
}

/// Format a non-zero [`Handicap`] as e.g. `+50kg`, `25% intake`, or `+50kg, 25% intake`.
pub(crate) fn format_handicap(handicap: Handicap) -> Option<String> {
    match (handicap.mass, handicap.intake_restriction) {
        (0, 0) => None,
        (mass, 0) => Some(format!("+{mass}kg")),
        (0, tres) => Some(format!("{tres}% intake")),
        (mass, tres) => Some(format!("+{mass}kg, {tres}% intake")),
    }
}

/// One connected driver's in-game totals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Driver {
    pub(crate) points: u32,
    pub(crate) yellows: u32,
    pub(crate) collisions: u32,
    /// Current safety rating in hundredths (`0..=499`, neutral `250`).
    pub(crate) safety_rating: i16,
}

impl Default for Driver {
    fn default() -> Self {
        Self {
            points: 0,
            yellows: 0,
            collisions: 0,
            safety_rating: SAFETY_NEUTRAL,
        }
    }
}
