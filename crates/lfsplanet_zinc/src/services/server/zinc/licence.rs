//! Licence ladder and per-driver in-game totals.

use std::{collections::BTreeMap, fmt};

use anyhow::ensure;
use insim::core::vehicle::Vehicle;
use insim_extra::kitcar::director::Handicap;
use sea_orm::{DatabaseConnection, EntityTrait, QueryOrder};

use crate::{models::vehicle as zinc_vehicle, safety::SAFETY_NEUTRAL};

/// Maximum payload length for an LFS `IS_MTC` chat packet.
const MTC_MAX_BYTES: usize = 127;

/// One vehicle entry on a licence rung: a base LFS vehicle plus its ZINC
/// performance handicap (ballast / intake restriction).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LadderEntry {
    pub(crate) vehicle: Vehicle,
    pub(crate) handicap: Handicap,
    pub(crate) tyres: crate::tyres::TyreChoices,
    pub(crate) min_safety_rating: Option<i16>,
}

impl LadderEntry {
    #[cfg(test)]
    pub(crate) fn unrestricted(vehicle: Vehicle) -> Self {
        Self {
            vehicle,
            handicap: Handicap::default(),
            tyres: crate::tyres::TyreChoices::default(),
            min_safety_rating: None,
        }
    }

    /// True if running `actual` satisfies this entry's minimum restrictions.
    pub(crate) fn satisfied_by(&self, actual: Handicap) -> bool {
        actual.mass >= self.handicap.mass
            && actual.intake_restriction >= self.handicap.intake_restriction
    }

    /// Short human-readable restriction summary, or `None` when unrestricted.
    pub(crate) fn handicap_label(&self) -> Option<String> {
        format_handicap(self.handicap)
    }
}

impl fmt::Display for LadderEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.handicap_label() {
            Some(label) => write!(f, "{}({label})", self.vehicle),
            None => write!(f, "{}", self.vehicle),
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

/// Formats `{prefix}{cars}{suffix}` guaranteed to fit within [`MTC_MAX_BYTES`].
pub(crate) fn format_with_cars(
    prefix: &str,
    driver: Driver,
    ladder: &Ladder,
    suffix: &str,
) -> String {
    let budget = MTC_MAX_BYTES.saturating_sub(prefix.len() + suffix.len());
    let cars = driver.car_list_fitted(ladder, budget);
    let mut text = format!("{prefix}{cars}{suffix}");
    if text.len() > MTC_MAX_BYTES {
        let mut end = MTC_MAX_BYTES;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
    }
    text
}

/// One rung on the licence ladder: the points required and the cars it unlocks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Rung {
    pub(crate) points_required: u32,
    pub(crate) vehicles: Vec<LadderEntry>,
}

/// A licence ladder, sorted ascending by `points_required`. Rungs stack.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Ladder(Vec<Rung>);

impl Ladder {
    /// Build a ladder where rung `n` requires `n` points (all unrestricted).
    #[cfg(test)]
    pub(crate) fn new(rungs: Vec<Vec<Vehicle>>) -> Self {
        Self(
            rungs
                .into_iter()
                .enumerate()
                .filter(|(_, vehicles)| !vehicles.is_empty())
                .map(|(index, vehicles)| Rung {
                    points_required: u32::try_from(index).unwrap_or(u32::MAX),
                    vehicles: vehicles
                        .into_iter()
                        .map(LadderEntry::unrestricted)
                        .collect(),
                })
                .collect(),
        )
    }

    /// Build a ladder from `(points_required, LadderEntry)` pairs.
    pub(crate) fn from_entries(entries: impl IntoIterator<Item = (u32, LadderEntry)>) -> Self {
        let mut grouped: BTreeMap<u32, Vec<LadderEntry>> = BTreeMap::new();
        for (points, entry) in entries {
            grouped.entry(points).or_default().push(entry);
        }
        Self(
            grouped
                .into_iter()
                .map(|(points_required, vehicles)| Rung {
                    points_required,
                    vehicles,
                })
                .collect(),
        )
    }

    /// Lowest `points_required` needed to drive any variant of `car`, if it is
    /// on the ladder at all.
    pub(crate) fn min_points_for(&self, car: Vehicle) -> Option<u32> {
        self.0
            .iter()
            .find(|rung| rung.vehicles.iter().any(|entry| entry.vehicle == car))
            .map(|rung| rung.points_required)
    }

    /// Load the licence ladder from `zinc_vehicle`, failing unless at least one
    /// starter vehicle (`points_required == 0`) is present.
    pub(crate) async fn load(database: &DatabaseConnection) -> anyhow::Result<Self> {
        let rows = zinc_vehicle::Entity::find()
            .order_by_asc(zinc_vehicle::Column::PointsRequired)
            .order_by_asc(zinc_vehicle::Column::Id)
            .all(database)
            .await?;
        let ladder = Self::from_entries(rows.into_iter().filter_map(|row| {
            let points = u32::try_from(row.points_required).ok()?;
            let handicap = row.handicap();
            Some((
                points,
                LadderEntry {
                    vehicle: row.vehicle_id.0,
                    handicap,
                    tyres: row.tyres,
                    min_safety_rating: row.min_safety_rating,
                },
            ))
        }));
        ensure!(
            ladder
                .0
                .first()
                .is_some_and(|rung| rung.points_required == 0 && !rung.vehicles.is_empty()),
            "zinc_vehicle has no starter vehicles (points_required = 0); seed assets/zinc/vehicles.yaml first"
        );
        Ok(ladder)
    }
}

#[cfg(test)]
pub(crate) fn test_ladder() -> Ladder {
    Ladder::new(vec![
        vec![Vehicle::Uf1, Vehicle::Xfg],
        vec![Vehicle::Mod(0x1D_FF72)],
        vec![Vehicle::Xfr],
        vec![Vehicle::Xrg],
        vec![Vehicle::Xrt, Vehicle::Rb4, Vehicle::Fxo],
        vec![Vehicle::Lx4],
    ])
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

impl Driver {
    /// The ladder entries this driver has unlocked on `ladder`.
    pub(crate) fn unlocked_entries<'a>(
        &self,
        ladder: &'a Ladder,
    ) -> impl Iterator<Item = &'a LadderEntry> + 'a {
        let points = self.points;
        let safety_rating = self.safety_rating;
        ladder
            .0
            .iter()
            .take_while(move |rung| rung.points_required <= points)
            .flat_map(|rung| rung.vehicles.iter())
            .filter(move |entry| {
                entry
                    .min_safety_rating
                    .is_none_or(|min| safety_rating >= min)
            })
    }

    /// Lowest SR requirement among points-earned variants that fit the selected
    /// handicap. `None` handicap is used for garage hints before a setup is known.
    pub(crate) fn safety_required_for(
        &self,
        ladder: &Ladder,
        vehicle: Vehicle,
        handicap: Option<Handicap>,
    ) -> Option<i16> {
        ladder
            .0
            .iter()
            .take_while(|rung| rung.points_required <= self.points)
            .flat_map(|rung| &rung.vehicles)
            .filter(|entry| {
                entry.vehicle == vehicle && handicap.is_none_or(|h| entry.satisfied_by(h))
            })
            .map(|entry| entry.min_safety_rating.unwrap_or(0))
            .min()
            .filter(|&min| self.safety_rating < min)
    }

    /// True if this driver has unlocked an entry for `vehicle` whose
    /// restrictions are satisfied by `handicap`.
    pub(crate) fn can_drive(&self, ladder: &Ladder, vehicle: Vehicle, handicap: Handicap) -> bool {
        self.unlocked_entries(ladder)
            .any(|entry| entry.vehicle == vehicle && entry.satisfied_by(handicap))
    }

    /// The least-restricted unlocked entry for `vehicle` (if the driver has
    /// unlocked at least one variant of it).
    pub(crate) fn best_unlocked_for<'a>(
        &self,
        ladder: &'a Ladder,
        vehicle: Vehicle,
    ) -> Option<&'a LadderEntry> {
        self.unlocked_entries(ladder)
            .filter(|entry| entry.vehicle == vehicle)
            .min_by_key(|entry| (entry.handicap.intake_restriction, entry.handicap.mass))
    }

    /// The next rung above this driver's current points, if any are left.
    pub(crate) fn next_rung<'a>(&self, ladder: &'a Ladder) -> Option<&'a Rung> {
        ladder
            .0
            .iter()
            .find(|rung| rung.points_required > self.points)
    }

    /// Ladder entries newly available after a points or SR change.
    pub(crate) fn unlocked_since<'a>(
        &self,
        before: Self,
        ladder: &'a Ladder,
    ) -> impl Iterator<Item = &'a LadderEntry> + 'a {
        self.unlocked_entries(ladder).filter(move |entry| {
            !before
                .unlocked_entries(ladder)
                .any(|old| std::ptr::eq(old, *entry))
        })
    }

    pub(crate) fn car_list(&self, ladder: &Ladder) -> String {
        self.unlocked_entries(ladder)
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Space-separated unlocked cars fitted within `max_bytes` for LFS `IS_MTC`
    /// chat messages (127-byte hard limit). Appends ` (+N more)` when truncated,
    /// or falls back to `{unlocked}/{total}` if the budget is too tight.
    pub(crate) fn car_list_fitted(&self, ladder: &Ladder, max_bytes: usize) -> String {
        let names: Vec<String> = self
            .unlocked_entries(ladder)
            .map(ToString::to_string)
            .collect();
        let full = names.join(" ");
        if full.len() <= max_bytes {
            return full;
        }

        let mut prefix = String::new();
        let mut best: Option<String> = None;
        for (index, name) in names.iter().enumerate() {
            if index > 0 {
                prefix.push(' ');
            }
            prefix.push_str(name);
            let remaining = names.len() - (index + 1);
            if remaining == 0 {
                break;
            }
            let candidate = format!("{prefix} (+{remaining} more)");
            if candidate.len() <= max_bytes {
                best = Some(candidate);
            } else {
                break;
            }
        }
        if let Some(fitted) = best {
            return fitted;
        }

        let total: usize = ladder.0.iter().map(|r| r.vehicles.len()).sum();
        let summary = format!("{}/{total}", names.len());
        if summary.len() <= max_bytes {
            summary
        } else {
            String::new()
        }
    }
}
