//! End-of-race class ranking, podium bonus points, and safety rating scoring.

use std::collections::{HashMap, HashSet};

use lfsplanet_zinc::{
    safety::{SafetyMode, ScoringEntry, ScoringIncident, compute_race_delta},
    services::record::{EntryRecord, IncidentRecord},
};

/// Minimum human entrants in a class (or overall in a single-class race)
/// required to award podium bonus points.
const MIN_CLASS_STARTERS: usize = 2;

/// Bonus points for 1st, 2nd, and 3rd clean finishers in a qualifying class,
/// on top of the +1 participation point awarded on `Res`.
const CLASS_BONUS_POINTS: [u32; 3] = [3, 2, 1];

/// Total points earned by a driver at the end of a race, combining finish
/// points and any class/podium bonus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PointsAward {
    pub(crate) uname: String,
    pub(crate) total: u32,
    pub(crate) finish: u32,
    pub(crate) bonus: Option<BonusAward>,
}

/// Class/podium bonus points earned by a driver at the end of a race.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BonusAward {
    pub(crate) uname: String,
    pub(crate) bonus: u32,
    /// 1-based position within class (or overall for single-class races).
    pub(crate) position: u8,
    pub(crate) class: Option<String>,
}

/// Safety rating delta earned or lost by a driver at the end of a race.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SafetyAward {
    pub(crate) uname: String,
    pub(crate) delta: i16,
}

pub(super) fn score_safety(
    mode: SafetyMode,
    entries: &mut [EntryRecord],
    incidents: &[IncidentRecord],
) -> Vec<SafetyAward> {
    let human_starters = entries.len();
    let mut by_driver: HashMap<String, Vec<ScoringIncident>> = HashMap::new();
    for incident in incidents {
        by_driver
            .entry(incident.driver.uname.to_lowercase())
            .or_default()
            .push(ScoringIncident {
                kind: incident.kind,
                lap: incident.lap,
                closing_speed: incident.closing_speed,
                other: incident.other.as_ref().map(|d| d.uname.to_lowercase()),
                occurred_at: Some(incident.at),
            });
    }
    let mut awards = Vec::with_capacity(entries.len());
    for entry in entries.iter_mut() {
        let key = entry.driver.uname.to_lowercase();
        let scoring = ScoringEntry {
            status: entry.status,
            confirm: entry.confirm,
            laps_done: entry.laps_done,
            race_time: entry.race_time,
            best_lap: entry.best_lap,
            incidents: by_driver.remove(&key).unwrap_or_default(),
        };
        let delta = compute_race_delta(mode, human_starters, &scoring);
        entry.safety_delta = delta;
        awards.push(SafetyAward {
            uname: entry.driver.uname.clone(),
            delta,
        });
    }
    awards
}

/// Assign 1-based `class_position` to every classified finisher with a class
/// and award [`CLASS_BONUS_POINTS`] to top-3 clean finishers in each qualifying
/// class (or overall for unclassed races).
pub(super) fn assign_and_award_classes(
    entries: &mut [EntryRecord],
    awarded: &HashSet<String>,
) -> Vec<BonusAward> {
    let mut starters_by_group: HashMap<Option<String>, usize> = HashMap::new();
    for entry in entries.iter() {
        *starters_by_group.entry(entry.class.clone()).or_default() += 1;
    }

    let mut classified: Vec<(usize, u8)> = entries
        .iter()
        .enumerate()
        .filter_map(|(idx, entry)| Some((idx, entry.finish_position?)))
        .collect();
    classified.sort_by_key(|&(_, pos)| pos);

    let mut next_pos: HashMap<Option<String>, u8> = HashMap::new();
    let mut bonuses = Vec::new();
    for (idx, _) in classified {
        let group = entries[idx].class.as_ref();
        let pos = if let Some(slot) = next_pos.get_mut(&group.cloned()) {
            *slot = slot.saturating_add(1);
            *slot
        } else {
            let _ = next_pos.insert(group.cloned(), 1);
            1
        };
        if group.is_some() {
            entries[idx].class_position = Some(pos);
        }
        let starters = starters_by_group
            .get(&entries[idx].class)
            .copied()
            .unwrap_or(0);
        if starters < MIN_CLASS_STARTERS {
            continue;
        }
        if !awarded.contains(&entries[idx].driver.uname.to_lowercase()) {
            continue;
        }
        let Some(&bonus) = pos
            .checked_sub(1)
            .and_then(|zero_based| CLASS_BONUS_POINTS.get(usize::from(zero_based)))
        else {
            continue;
        };
        entries[idx].points = entries[idx].points.saturating_add(bonus);
        bonuses.push(BonusAward {
            uname: entries[idx].driver.uname.clone(),
            bonus,
            position: pos,
            class: entries[idx].class.clone(),
        });
    }
    bonuses
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use insim::{core::vehicle::Vehicle, insim::RaceConfirmFlags};
    use lfsplanet_zinc::{models::entry::EntryStatus, services::record::DriverName};

    use super::*;

    fn entry(uname: &str, class: Option<&str>, pos: Option<u8>, points: u32) -> EntryRecord {
        EntryRecord {
            driver: DriverName {
                uname: uname.into(),
                pname: uname.into(),
            },
            vehicle: Vehicle::Xrg,
            zinc_vehicle_id: None,
            class: class.map(str::to_owned),
            class_position: None,
            grid_position: None,
            status: if pos.is_some() {
                EntryStatus::Finished
            } else {
                EntryStatus::Dnf
            },
            finish_position: pos,
            confirm: pos.map(|_| RaceConfirmFlags::CONFIRMED),
            race_time: pos.map(|_| Duration::from_millis(271_340)),
            best_lap: Some(Duration::from_millis(89_120)),
            best_lap_number: Some(2),
            laps_done: if pos.is_some() { 3 } else { 1 },
            pit_stops: 0,
            points,
            safety_delta: if pos.is_some() { 14 } else { -3 },
        }
    }

    #[test]
    fn ranks_each_class_independently() {
        let mut entries = vec![
            entry("b2", Some("Class B"), Some(4), 0),
            entry("a1", Some("Class A"), Some(1), 0),
            entry("b1", Some("Class B"), Some(2), 0),
            entry("a2", Some("Class A"), Some(3), 0),
            entry("a_dnf", Some("Class A"), None, 0),
            entry("open", None, Some(5), 0),
        ];
        let _ = assign_and_award_classes(&mut entries, &HashSet::new());
        let by_name: HashMap<&str, Option<u8>> = entries
            .iter()
            .map(|e| (e.driver.uname.as_str(), e.class_position))
            .collect();
        assert_eq!(by_name["a1"], Some(1));
        assert_eq!(by_name["a2"], Some(2));
        assert_eq!(by_name["b1"], Some(1));
        assert_eq!(by_name["b2"], Some(2));
        assert_eq!(by_name["a_dnf"], None);
        assert_eq!(by_name["open"], None);
    }

    #[test]
    fn awards_class_bonuses_respecting_min_starters_and_clean_finishes() {
        let mut entries = vec![
            entry("a1", Some("Class A"), Some(1), 1),
            entry("a2", Some("Class A"), Some(3), 1),
            entry("a_dnf", Some("Class A"), None, 0),
            entry("b1", Some("Class B"), Some(2), 1),
        ];
        let awarded: HashSet<String> = ["a1", "a2", "b1"].map(str::to_owned).into();
        let bonuses = assign_and_award_classes(&mut entries, &awarded);

        let points: HashMap<&str, u32> = entries
            .iter()
            .map(|e| (e.driver.uname.as_str(), e.points))
            .collect();
        assert_eq!((points["a1"], points["a2"], points["a_dnf"]), (4, 3, 0));
        assert_eq!(points["b1"], 1);
        assert_eq!(bonuses.len(), 2);
        assert_eq!((bonuses[0].uname.as_str(), bonuses[0].bonus), ("a1", 3));
        assert_eq!((bonuses[1].uname.as_str(), bonuses[1].bonus), ("a2", 2));
    }

    #[test]
    fn awards_podium_bonuses_for_single_class_races() {
        let mut entries = vec![
            entry("p1", None, Some(1), 1),
            entry("p2", None, Some(2), 1),
            entry("p3", None, Some(3), 1),
            entry("p4", None, Some(4), 1),
        ];
        let awarded: HashSet<String> = ["p1", "p2", "p3", "p4"].map(str::to_owned).into();
        let bonuses = assign_and_award_classes(&mut entries, &awarded);

        let points: HashMap<&str, u32> = entries
            .iter()
            .map(|e| (e.driver.uname.as_str(), e.points))
            .collect();
        assert_eq!(
            (points["p1"], points["p2"], points["p3"], points["p4"]),
            (4, 3, 2, 1)
        );
        assert_eq!(bonuses.len(), 3);
    }
}
