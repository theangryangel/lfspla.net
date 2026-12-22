//! The race being recorded, held in memory until it has results.
//!
//! Only a race with at least one classified result is written: one that ends
//! early, or that ZINC stops in the middle of, leaves nothing behind. Drivers
//! and cars are captured as entrants join, since they may leave before the
//! end; the rest of each entry comes from the race tracker as the session
//! ends, while the world still holds the results.

use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

use insim::{
    core::vehicle::Vehicle,
    identifiers::{ConnectionId, PlayerId},
    insim::{PlayerType, RaceConfirmFlags, Res},
};
use insim_extra::{
    director::Handicap,
    world::{
        World,
        race::{EntrantId, FinishStatus},
    },
};
use time::OffsetDateTime;

use super::scoring::{
    BonusAward, PointsAward, SafetyAward, assign_and_award_classes, score_safety,
};
use crate::{
    models::{entry::EntryStatus, incident::IncidentKind},
    race_length::RaceLength,
    safety::{CONTACT_MERGE_WINDOW, DISQUALIFIED, SafetyMode, incident_label, incident_points},
    services::{
        record::{DriverName, EntryRecord, IncidentRecord, RaceRecord},
        server::{replays::SavedReplay, rotation::ZincComboMeta},
    },
};

/// The finished race record, optional pre-captured replay, and awards to deliver.
pub(crate) struct FinishedRace {
    pub(crate) record: RaceRecord,
    pub(crate) replay: Option<SavedReplay>,
    pub(crate) point_awards: Vec<PointsAward>,
    pub(crate) safety_awards: Vec<SafetyAward>,
}

/// Live feedback returned when an incident adds `x`-points to a driver's race total.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct IncidentFeedback {
    pub(crate) added_x: u8,
    pub(crate) total_x: u8,
    pub(crate) cap: u8,
    pub(crate) label: &'static str,
    pub(crate) crossed_warning: bool,
    pub(crate) crossed_cap: bool,
}

#[derive(Debug, Clone, Copy)]
struct RecentContact {
    at: Instant,
    record_idx: usize,
    peak_speed: f32,
    awarded_x: u8,
}

#[derive(Debug, Clone, Copy)]
struct ActiveBlueFlag {
    car_behind: Option<PlayerId>,
    collided: bool,
}

#[derive(Debug, Clone)]
struct Entrant {
    driver: DriverName,
    vehicle: Vehicle,
    handicap: Option<Handicap>,
    /// Final confirmation flags can differ from the earlier FIN notification.
    confirm: Option<RaceConfirmFlags>,
}

/// A race in progress.
#[derive(Debug)]
pub(crate) struct Race {
    /// Captured at race start so every result uses the same event rate.
    pub(super) xp_rate: u8,
    meta: Option<ZincComboMeta>,
    track: insim::core::track::Track,
    layout: Option<String>,
    length: RaceLength,
    must_pit: bool,
    started_at: OffsetDateTime,
    entrants: HashMap<EntrantId, Entrant>,
    /// Drivers who earned finish points this race (by lower-case username):
    /// at most one award per driver even if LFS sends `Res` more than once.
    awarded: HashSet<String>,
    incidents: Vec<IncidentRecord>,
    active_blue_flags: HashMap<PlayerId, ActiveBlueFlag>,
    recent_contacts: HashMap<(PlayerId, PlayerId), RecentContact>,
    /// Accumulated per-race incident points (`x`) by lower-case username.
    incident_x: HashMap<String, u8>,
    /// One vote per account; only aggregate counts are persisted.
    votes: HashMap<String, bool>,
    vote_deadlines: HashMap<String, Instant>,
    /// Replay saved by LFS before `session_ended` fired, if observed.
    replay: Option<SavedReplay>,
}

/// An incident's details, for [`Race::incident`].
#[derive(Debug)]
pub(crate) struct Incident {
    pub(crate) kind: IncidentKind,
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
    pub(crate) fn start(
        world: &World,
        layout: Option<String>,
        length: RaceLength,
        must_pit: bool,
        meta: Option<ZincComboMeta>,
        xp_rate: u8,
    ) -> Option<Self> {
        Some(Self {
            xp_rate,
            meta,
            track: world.track()?,
            layout: layout.and_then(|name| {
                let trimmed = name.trim();
                (!trimmed.is_empty()).then(|| trimmed.to_owned())
            }),
            length,
            must_pit,
            started_at: OffsetDateTime::now_utc(),
            entrants: HashMap::new(),
            awarded: HashSet::new(),
            incidents: Vec::new(),
            active_blue_flags: HashMap::new(),
            recent_contacts: HashMap::new(),
            incident_x: HashMap::new(),
            votes: HashMap::new(),
            vote_deadlines: HashMap::new(),
            replay: None,
        })
    }

    /// Attach a replay observed while this race is still active if it matches
    /// the track and none has been recorded yet.
    pub(crate) fn try_attach_replay(&mut self, replay: &SavedReplay) -> bool {
        if self.replay.is_none() && replay.track == self.track {
            self.replay = Some(replay.clone());
            true
        } else {
            false
        }
    }

    #[cfg(test)]
    pub(super) fn vote_round(&self) -> OffsetDateTime {
        self.started_at
    }

    pub(crate) fn safety_mode(&self) -> SafetyMode {
        self.meta
            .as_ref()
            .map_or(SafetyMode::Standard, |meta| meta.safety_mode)
    }

    fn voter<'a>(&self, world: &'a World, ucid: ConnectionId) -> Option<&'a str> {
        let conn = world.connection(ucid)?;
        if conn.uname.is_empty()
            || !world
                .session()
                .is_some_and(insim_extra::world::game::SessionKind::is_race)
            || world.players_of(ucid).any(|player| {
                world
                    .entrant_by_plid(player.plid)
                    .is_some_and(|entrant| matches!(entrant.status, FinishStatus::Racing))
            })
        {
            return None;
        }
        self.entrants
            .iter()
            .any(|(id, entrant)| {
                entrant.driver.uname.eq_ignore_ascii_case(&conn.uname)
                    && world.entrant(*id).is_some_and(|state| {
                        matches!(
                            state.status,
                            FinishStatus::Finished {
                                result_num: Some(0..=254),
                                ..
                            }
                        )
                    })
            })
            .then_some(conn.uname.as_str())
    }

    #[cfg(test)]
    pub(super) fn vote_view(
        &self,
        world: &World,
        ucid: ConnectionId,
    ) -> Option<(OffsetDateTime, Option<bool>)> {
        let uname = self.voter(world, ucid)?;
        Some((
            self.started_at,
            self.votes.get(&uname.to_lowercase()).copied(),
        ))
    }

    pub(crate) fn offer_vote(&mut self, world: &World, id: EntrantId, now: Instant) {
        let Some(entrant) = self.entrants.get(&id) else {
            return;
        };
        let ucid = world
            .connections()
            .find(|conn| conn.uname.eq_ignore_ascii_case(&entrant.driver.uname))
            .map(|conn| conn.ucid);
        if let Some(ucid) = ucid
            && let Some(uname) = self.voter(world, ucid)
        {
            self.vote_deadlines
                .entry(uname.to_lowercase())
                .or_insert(now + Duration::from_secs(20));
        }
    }

    fn open_vote(
        &self,
        world: &World,
        ucid: ConnectionId,
        now: Instant,
    ) -> Option<(String, Instant)> {
        let uname = self.voter(world, ucid)?.to_lowercase();
        let deadline = *self.vote_deadlines.get(&uname)?;
        (now < deadline && !self.votes.contains_key(&uname)).then_some((uname, deadline))
    }

    pub(crate) fn vote_prompt(
        &self,
        world: &World,
        ucid: ConnectionId,
        now: Instant,
    ) -> Option<(OffsetDateTime, Instant)> {
        let (_, deadline) = self.open_vote(world, ucid, now)?;
        Some((self.started_at, deadline))
    }

    pub(crate) fn vote(
        &mut self,
        world: &World,
        ucid: ConnectionId,
        round: OffsetDateTime,
        up: bool,
        now: Instant,
    ) {
        if round == self.started_at
            && let Some((uname, _)) = self.open_vote(world, ucid, now)
        {
            self.votes.insert(uname, up);
        }
    }

    fn vote_counts(&self) -> (i32, i32) {
        let upvotes = self.votes.values().filter(|&&up| up).count();
        let downvotes = self.votes.len() - upvotes;
        (
            i32::try_from(upvotes).unwrap_or(i32::MAX),
            i32::try_from(downvotes).unwrap_or(i32::MAX),
        )
    }

    pub(crate) fn exceeded_incident_cap(&self, uname: &str) -> Option<u8> {
        let cap = self.safety_mode().incident_cap()?;
        let total = self
            .incident_x
            .get(&uname.to_lowercase())
            .copied()
            .unwrap_or(0);
        (total >= cap).then_some(cap)
    }

    pub(crate) fn joined(
        &mut self,
        world: &World,
        id: EntrantId,
        plid: PlayerId,
        handicap: Option<Handicap>,
    ) {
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
                handicap,
                confirm: None,
            },
        );
    }

    pub(super) fn confirm_result(&mut self, world: &World, res: &Res) {
        let matches = |id: EntrantId, entrant: &Entrant| {
            entrant.driver.uname.eq_ignore_ascii_case(&res.uname)
                && world
                    .entrant(id)
                    .is_some_and(|state| state.plid == res.plid || res.plid == PlayerId(0))
        };
        let id = world
            .entrant_by_plid(res.plid)
            .and_then(|state| {
                self.entrants
                    .get(&state.id)
                    .filter(|entrant| matches(state.id, entrant))
                    .map(|_| state.id)
            })
            .or_else(|| {
                // Results may arrive after a driver leaves. Only use an
                // unambiguous identity; never attach an old result to a rejoin.
                let mut candidates = self
                    .entrants
                    .iter()
                    .filter(|(id, entrant)| matches(**id, entrant))
                    .map(|(id, _)| *id);
                let first = candidates.next()?;
                candidates.next().is_none().then_some(first)
            });
        if let Some(entrant) = id.and_then(|id| self.entrants.get_mut(&id)) {
            entrant.confirm = Some(res.confirm);
        }
    }

    pub(crate) fn set_handicap(&mut self, world: &World, plid: PlayerId, handicap: Handicap) {
        let Some(id) = world.entrant_by_plid(plid).map(|entrant| entrant.id) else {
            return;
        };
        if let Some(entrant) = self.entrants.get_mut(&id) {
            entrant.handicap = Some(handicap);
        }
    }

    pub(crate) fn award(&mut self, uname: &str) -> bool {
        self.awarded.insert(uname.to_lowercase())
    }

    fn entrant_for(&self, world: &World, plid: PlayerId) -> Option<&Entrant> {
        let id = world.entrant_by_plid(plid)?.id;
        self.entrants.get(&id)
    }

    fn push_incident(
        &mut self,
        world: &World,
        plid: PlayerId,
        incident: Incident,
    ) -> Option<(usize, String)> {
        let state = world.entrant_by_plid(plid)?;
        let driver = self.entrants.get(&state.id)?.driver.clone();
        let other = incident
            .other
            .and_then(|pid| self.entrant_for(world, pid))
            .map(|e| e.driver.clone());
        let lap = state.laps_done.checked_add(1);
        let uname = driver.uname.clone();
        let idx = self.incidents.len();
        self.incidents.push(IncidentRecord {
            driver,
            other,
            kind: incident.kind,
            lap,
            at: OffsetDateTime::now_utc(),
            closing_speed: incident.closing_speed,
            detail: incident.detail,
        });
        Some((idx, uname))
    }

    pub(crate) fn incident(
        &mut self,
        world: &World,
        plid: PlayerId,
        incident: Incident,
    ) -> Option<IncidentFeedback> {
        let kind = incident.kind;
        let speed = incident.closing_speed;
        let (_, uname) = self.push_incident(world, plid, incident)?;
        let added_x = incident_points(self.safety_mode(), kind, speed);
        self.add_incident_x(&uname, added_x, incident_label(kind, speed))
    }

    /// Record a car-to-car contact for `plid`, merging rapid `IS_CON` bursts
    /// against `other` within [`CONTACT_MERGE_WINDOW`]. Returns
    /// `(is_new_contact, feedback)`.
    pub(crate) fn record_collision(
        &mut self,
        world: &World,
        plid: PlayerId,
        other: PlayerId,
        closing_speed: f32,
        now: Instant,
    ) -> (bool, Option<IncidentFeedback>) {
        let mode = self.safety_mode();
        let (is_new, uname, peak_speed, delta_x) = if let Some(prev) =
            self.recent_contacts.get_mut(&(plid, other))
            && now.saturating_duration_since(prev.at) <= CONTACT_MERGE_WINDOW
        {
            let Some(uname) = world
                .entrant_by_plid(plid)
                .and_then(|state| self.entrants.get(&state.id))
                .map(|e| e.driver.uname.clone())
            else {
                return (false, None);
            };
            prev.at = now;
            if closing_speed > prev.peak_speed {
                prev.peak_speed = closing_speed;
                if let Some(rec) = self.incidents.get_mut(prev.record_idx) {
                    rec.closing_speed = Some(closing_speed);
                }
            }
            let new_x = incident_points(mode, IncidentKind::Collision, Some(prev.peak_speed));
            let delta_x = new_x.saturating_sub(prev.awarded_x);
            prev.awarded_x = prev.awarded_x.max(new_x);
            (false, uname, prev.peak_speed, delta_x)
        } else {
            let Some((record_idx, uname)) = self.push_incident(
                world,
                plid,
                Incident {
                    other: Some(other),
                    closing_speed: Some(closing_speed),
                    ..Incident::new(IncidentKind::Collision)
                },
            ) else {
                return (false, None);
            };
            let awarded_x = incident_points(mode, IncidentKind::Collision, Some(closing_speed));
            let _ = self.recent_contacts.insert(
                (plid, other),
                RecentContact {
                    at: now,
                    record_idx,
                    peak_speed: closing_speed,
                    awarded_x,
                },
            );
            (true, uname, closing_speed, awarded_x)
        };
        let feedback = self.add_incident_x(
            &uname,
            delta_x,
            incident_label(IncidentKind::Collision, Some(peak_speed)),
        );
        (is_new, feedback)
    }

    fn add_incident_x(
        &mut self,
        uname: &str,
        added_x: u8,
        label: &'static str,
    ) -> Option<IncidentFeedback> {
        if added_x == 0 {
            return None;
        }
        let mode = self.safety_mode();
        let cap = mode.incident_cap()?;
        let warning = mode.incident_warning().unwrap_or(cap);
        let entry = self.incident_x.entry(uname.to_lowercase()).or_insert(0);
        let before = *entry;
        *entry = before.saturating_add(added_x);
        let total_x = *entry;
        Some(IncidentFeedback {
            added_x,
            total_x,
            cap,
            label,
            crossed_warning: before < warning && total_x >= warning && total_x < cap,
            crossed_cap: before < cap && total_x >= cap,
        })
    }

    pub(crate) fn blue_flag_shown(
        &mut self,
        world: &World,
        plid: PlayerId,
        car_behind: Option<PlayerId>,
    ) {
        let _ = self.active_blue_flags.insert(
            plid,
            ActiveBlueFlag {
                car_behind,
                collided: false,
            },
        );
        let _ = self.incident(
            world,
            plid,
            Incident {
                other: car_behind,
                ..Incident::new(IncidentKind::BlueFlag)
            },
        );
    }

    pub(crate) fn mark_blue_flag_collision(&mut self, plid: PlayerId) {
        if let Some(flag) = self.active_blue_flags.get_mut(&plid) {
            flag.collided = true;
        }
    }

    pub(crate) fn blue_flag_cleared(&mut self, world: &World, plid: PlayerId) -> bool {
        let Some(flag) = self.active_blue_flags.remove(&plid) else {
            return false;
        };
        if !flag.collided {
            let _ = self.incident(
                world,
                plid,
                Incident {
                    other: flag.car_behind,
                    ..Incident::new(IncidentKind::BlueFlagYield)
                },
            );
            return self.safety_mode() != SafetyMode::Suspended;
        }
        false
    }

    /// The race as it ended, read from `world` while it still holds the
    /// results. One entry per driver: their best, if they rejoined. `None` if
    /// nobody was classified.
    ///
    /// Entrants still on track (`FinishStatus::Racing`) when the post-finish
    /// grace period expires are classified behind the crossers as `+N laps`
    /// finishers rather than DNFs, provided they completed at least one lap
    /// (and a mandatory pit stop if required).
    pub(crate) fn finish(self, world: &World) -> Option<FinishedRace> {
        let safety_mode = self.safety_mode();
        let (upvotes, downvotes) = self.vote_counts();
        let mut best: HashMap<String, EntryRecord> = HashMap::new();
        for (id, entrant) in self.entrants {
            let Some(entry) = build_entry(world, id, entrant, self.meta.as_ref(), self.must_pit)
            else {
                continue;
            };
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
        // Require at least one actual finisher before recording the race or
        // classifying still-racing entrants behind them.
        let Some(last_position) = best
            .values()
            .filter_map(|entry| entry.finish_position)
            .max()
        else {
            tracing::info!(track = %self.track, "race ended without results; not recorded");
            return None;
        };
        let mut awarded = self.awarded;
        classify_still_racing(
            &mut best,
            last_position,
            safety_mode.incident_cap(),
            &self.incident_x,
            &mut awarded,
        );
        let mut entries: Vec<EntryRecord> = best
            .into_iter()
            .map(|(key, entry)| EntryRecord {
                points: u32::from(awarded.contains(&key)),
                ..entry
            })
            .collect();
        let point_awards = award_points(&mut entries, &awarded, self.xp_rate);
        let safety_awards = score_safety(safety_mode, &mut entries, &self.incidents);
        let replay = self.replay;
        Some(FinishedRace {
            record: RaceRecord {
                upvotes,
                downvotes,
                combo_id: self.meta.map(|meta| meta.combo_id),
                track: self.track,
                layout: self.layout,
                length: self.length,
                safety_mode,
                replay_key: replay.as_ref().map(|saved| saved.key.clone()),
                started_at: self.started_at,
                ended_at: OffsetDateTime::now_utc(),
                entries,
                incidents: self.incidents,
            },
            replay,
            point_awards,
            safety_awards,
        })
    }
}

/// Build an [`EntryRecord`] for one entrant from the final `world` state.
fn build_entry(
    world: &World,
    id: EntrantId,
    entrant: Entrant,
    meta: Option<&ZincComboMeta>,
    must_pit: bool,
) -> Option<EntryRecord> {
    let state = world.entrant(id)?;
    let (status, finish_position, confirm, race_time) = match &state.status {
        FinishStatus::Finished {
            ttime,
            confirm,
            result_num,
            ..
        } => {
            let confirm = entrant.confirm.unwrap_or(*confirm);
            let position = result_num
                .filter(|&n| n != 255 && !confirm.intersects(DISQUALIFIED))
                .and_then(|n| n.checked_add(1));
            let status = if position.is_some() {
                EntryStatus::Finished
            } else {
                EntryStatus::Dnf
            };
            (status, position, Some(confirm), position.map(|_| *ttime))
        }
        FinishStatus::Racing
            if state.laps_done >= 1 && (!must_pit || !state.pit_stops.is_empty()) =>
        {
            (EntryStatus::Finished, None, None, None)
        }
        FinishStatus::Racing | FinishStatus::Dnf => (EntryStatus::Dnf, None, None, None),
    };
    let matched = meta.and_then(|meta| meta.resolve_entry(entrant.vehicle, entrant.handicap));
    Some(EntryRecord {
        driver: entrant.driver,
        vehicle: entrant.vehicle,
        zinc_vehicle_id: matched.map(|entry| entry.zinc_vehicle_id),
        class: matched.and_then(|entry| entry.class().map(str::to_owned)),
        class_position: None,
        grid_position: state.grid_position,
        status,
        finish_position,
        confirm,
        race_time,
        best_lap: state.best_lap,
        best_lap_number: state.best_lap_num,
        laps_done: state.laps_done,
        pit_stops: state.pit_stops.len(),
        points: 0,
        safety_delta: 0,
    })
}

/// Assign finishing positions behind `last_position` to still-racing entrants
/// that qualified as `+N laps` finishers, ordered by laps completed.
fn classify_still_racing(
    best: &mut HashMap<String, EntryRecord>,
    mut last_position: u8,
    incident_cap: Option<u8>,
    incident_x: &HashMap<String, u8>,
    awarded: &mut HashSet<String>,
) {
    let mut keys: Vec<String> = best
        .iter()
        .filter(|(_, entry)| {
            entry.status == EntryStatus::Finished && entry.finish_position.is_none()
        })
        .map(|(key, _)| key.clone())
        .collect();
    keys.sort_by(|a, b| {
        let ea = &best[a];
        let eb = &best[b];
        (
            Reverse(ea.laps_done),
            ea.best_lap.unwrap_or(Duration::MAX),
            ea.grid_position.unwrap_or(u8::MAX),
            a,
        )
            .cmp(&(
                Reverse(eb.laps_done),
                eb.best_lap.unwrap_or(Duration::MAX),
                eb.grid_position.unwrap_or(u8::MAX),
                b,
            ))
    });
    for key in keys {
        let Some(next_pos) = last_position.checked_add(1) else {
            break;
        };
        last_position = next_pos;
        if let Some(entry) = best.get_mut(&key) {
            entry.finish_position = Some(next_pos);
            let capped =
                incident_cap.is_some_and(|cap| incident_x.get(&key).copied().unwrap_or(0) >= cap);
            if !capped {
                let _ = awarded.insert(key);
            }
        }
    }
}

fn award_points(
    entries: &mut [EntryRecord],
    awarded: &HashSet<String>,
    xp_rate: u8,
) -> Vec<PointsAward> {
    let mut bonuses = assign_and_award_classes(entries, awarded);
    let rate = u32::from(xp_rate);
    for entry in entries.iter_mut() {
        entry.points *= rate;
    }
    for award in &mut bonuses {
        award.bonus *= rate;
    }
    let mut bonuses_by_driver: HashMap<String, BonusAward> = bonuses
        .into_iter()
        .map(|award| (award.uname.to_lowercase(), award))
        .collect();
    entries
        .iter()
        .filter(|entry| entry.points > 0)
        .map(|entry| {
            let key = entry.driver.uname.to_lowercase();
            PointsAward {
                uname: entry.driver.uname.clone(),
                total: entry.points,
                finish: rate,
                bonus: bonuses_by_driver.remove(&key),
            }
        })
        .collect()
}
