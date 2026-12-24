//! Per-driver in-game totals and chat formatting helpers.

use insim_extra::director::Handicap;

use crate::safety::SAFETY_NEUTRAL;

/// Maximum payload length for an LFS `IS_MTC` chat packet.
pub(in crate::services::server) const MTC_MAX_BYTES: usize = 127;

/// Fallback class name for vehicles without a configured class.
pub(in crate::services::server) const OTHER_VEHICLES_CLASS: &str = "Other vehicles";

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
