//! The race being recorded, held in memory until it has results.
//!
//! Only a race with at least one classified result is written: one that ends
//! early, or that ZINC stops in the middle of, leaves nothing behind. Drivers
//! and cars are captured as entrants join, since they may leave before the
//! end; the rest of each entry comes from the race tracker as the session
//! ends, while the world still holds the results.

use std::collections::HashMap;

use insim::{core::vehicle::Vehicle, identifiers::PlayerId, insim::PlayerType};
use insim_extra::world::{
    World,
    race::{EntrantId, FinishStatus},
};
use time::OffsetDateTime;

use crate::{
    models::{entry::EntryStatus, incident::IncidentKind},
    race_length::RaceLength,
    record::{DriverName, EntryRecord, IncidentRecord, RaceRecord},
};

/// A human entrant: who, and in what.
#[derive(Debug, Clone)]
struct Entrant {
    driver: DriverName,
    vehicle: Vehicle,
}

/// A race in progress.
#[derive(Debug)]
pub(crate) struct Race {
    track: insim::core::track::Track,
    layout: Option<String>,
    length: RaceLength,
    started_at: OffsetDateTime,
    entrants: HashMap<EntrantId, Entrant>,
    /// Points earned this race, by lower-case username: a driver who leaves
    /// and rejoins is a new entrant, but the same driver.
    points: HashMap<String, u32>,
    incidents: Vec<IncidentRecord>,
}

/// An incident's details, for [`Race::incident`].
#[derive(Debug)]
pub(crate) struct Incident {
    pub(crate) kind: IncidentKind,
    /// The other car, for contact.
    pub(crate) other: Option<PlayerId>,
    pub(crate) closing_speed: Option<f32>,
    pub(crate) detail: Option<serde_json::Value>,
}

impl Incident {
    pub(crate) fn new(kind: IncidentKind) -> Self {
        Self {
            kind,
            other: None,
            closing_speed: None,
            detail: None,
        }
    }
}

impl Race {
    /// A race starting on whatever the world has loaded. `None` if the world
    /// doesn't know the track.
    pub(crate) fn start(world: &World, length: RaceLength) -> Option<Self> {
        Some(Self {
            track: world.track()?,
            layout: world.layout().map(str::to_owned),
            length,
            started_at: OffsetDateTime::now_utc(),
            entrants: HashMap::new(),
            points: HashMap::new(),
            incidents: Vec::new(),
        })
    }

    /// Note who joined as `id`, if they're a human with a username.
    pub(crate) fn joined(&mut self, world: &World, id: EntrantId, plid: PlayerId) {
        let Some(player) = world
            .player(plid)
            .filter(|player| !player.ptype.contains(PlayerType::AI))
        else {
            return;
        };
        let Some(conn) = world
            .connection(player.ucid)
            .filter(|conn| !conn.uname.is_empty())
        else {
            return;
        };
        let _ = self.entrants.insert(
            id,
            Entrant {
                driver: DriverName {
                    uname: conn.uname.clone(),
                    pname: conn.pname.clone(),
                },
                vehicle: player.vehicle,
            },
        );
    }

    /// A point for `uname` this race. `Res` names the driver, so this works
    /// even if they've left the track.
    pub(crate) fn award(&mut self, uname: &str) {
        *self.points.entry(uname.to_lowercase()).or_default() += 1;
    }

    /// Note an incident for `plid`, if they're a human in this race.
    pub(crate) fn incident(&mut self, world: &World, plid: PlayerId, incident: Incident) {
        let entrant_of = |plid| {
            let id = world.entrant_by_plid(plid)?.id;
            self.entrants.get(&id)
        };
        let Some(entrant) = entrant_of(plid) else {
            return;
        };
        let other = incident
            .other
            .and_then(entrant_of)
            .map(|other| other.driver.clone());
        let lap = world
            .entrant_by_plid(plid)
            .and_then(|entrant| entrant.laps_done.checked_add(1));
        self.incidents.push(IncidentRecord {
            driver: entrant.driver.clone(),
            other,
            kind: incident.kind,
            lap,
            at: OffsetDateTime::now_utc(),
            closing_speed: incident.closing_speed,
            detail: incident.detail,
        });
    }

    /// The race as it ended, read from `world` while it still holds the
    /// results. One entry per driver: their best, if they rejoined. `None` if
    /// nobody was classified.
    pub(crate) fn finish(self, world: &World) -> Option<RaceRecord> {
        let mut best: HashMap<String, EntryRecord> = HashMap::new();
        let candidates = self.entrants.into_iter().filter_map(|(id, entrant)| {
            let state = world.entrant(id)?;
            let (status, finish_position, confirm, race_time) = match &state.status {
                FinishStatus::Finished {
                    ttime,
                    confirm,
                    result_num,
                    ..
                } => (
                    EntryStatus::Finished,
                    result_num.and_then(|n| n.checked_add(1)),
                    Some(*confirm),
                    Some(*ttime),
                ),
                // Still out there when the session ended counts as not
                // finishing.
                FinishStatus::Racing | FinishStatus::Dnf => (EntryStatus::Dnf, None, None, None),
            };
            Some(EntryRecord {
                driver: entrant.driver,
                vehicle: entrant.vehicle,
                grid_position: state.grid_position,
                status,
                finish_position,
                confirm,
                race_time,
                // From every completed lap, finished or not.
                best_lap: state.best_lap,
                best_lap_number: state.best_lap_num,
                laps_done: state.laps_done,
                pit_stops: state.pit_stops.len(),
                points: 0,
            })
        });
        for entry in candidates {
            let key = entry.driver.uname.to_lowercase();
            let rank = |entry: &EntryRecord| {
                (
                    entry.finish_position.is_some(),
                    entry.status == EntryStatus::Finished,
                    entry.laps_done,
                )
            };
            match best.get(&key) {
                Some(kept) if rank(kept) >= rank(&entry) => {}
                _ => {
                    let _ = best.insert(key, entry);
                }
            }
        }
        let entries: Vec<EntryRecord> = best
            .into_iter()
            .map(|(key, entry)| EntryRecord {
                points: self.points.get(&key).copied().unwrap_or_default(),
                ..entry
            })
            .collect();
        if !entries.iter().any(|entry| entry.finish_position.is_some()) {
            tracing::info!(track = %self.track, "race ended without results; not recorded");
            return None;
        }
        Some(RaceRecord {
            track: self.track,
            layout: self.layout,
            length: self.length,
            started_at: self.started_at,
            ended_at: OffsetDateTime::now_utc(),
            entries,
            incidents: self.incidents,
        })
    }
}
