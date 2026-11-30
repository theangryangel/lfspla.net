//! Deterministic server-side race report and key-moments generator.
//!
//! Turns a race's classified results and recorded [`incident::Model`] rows into
//! a concise summary paragraph and chronological highlights list for the race
//! detail page (and future Discord/OG previews).

use std::{
    borrow::Cow,
    collections::{BTreeMap, HashMap},
    hash::BuildHasher,
};

use lfsplanet_core::milliseconds::Milliseconds;
use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;

use crate::{
    models::{
        entry::EntryStatus,
        incident::{self, IncidentKind},
        stats::RaceResult,
    },
    safety::{CONTACT_HEAVY_MPS, CONTACT_LIGHT_MPS, CONTACT_MERGE_WINDOW},
};

const MAX_MOMENTS: usize = 12;

/// Structured narrative for a completed ZINC race.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = ZincRaceReport)]
pub struct RaceReport {
    /// Two to three sentences summarizing the race.
    pub summary: String,
    /// Chronological notable moments (contacts, yellows, penalties, fastest lap, retirements).
    pub moments: Vec<RaceMoment>,
}

/// One notable moment from a race.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = ZincRaceMoment)]
pub struct RaceMoment {
    /// Lap number (from 1), if known.
    pub lap: Option<i32>,
    /// Category used for iconography and styling.
    pub kind: RaceMomentKind,
    /// Human-readable description of what happened.
    pub text: String,
}

/// Classification of a [`RaceMoment`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RaceMomentKind {
    Highlight,
    FastestLap,
    Contact,
    YellowFlag,
    Penalty,
    Retirement,
    Yield,
}

type OrderedMoment = (i32, u8, RaceMoment);

fn push_moment(
    moments: &mut Vec<OrderedMoment>,
    sort_lap: i32,
    order: u8,
    lap: Option<i32>,
    kind: RaceMomentKind,
    text: String,
) {
    moments.push((sort_lap, order, RaceMoment { lap, kind, text }));
}

/// Builds a [`RaceReport`] from a race's results, incidents, and driver display names.
pub fn build_race_report<S: BuildHasher>(
    results: &[RaceResult],
    incidents: &[incident::Model],
    names: &HashMap<i64, String, S>,
) -> RaceReport {
    let mut sentences: Vec<String> = Vec::new();
    let mut moments: Vec<OrderedMoment> = Vec::new();

    let winner = results.iter().find(|r| r.finish_position == Some(1));
    add_victory_sentences(results, winner, names, &mut sentences);
    add_mover_and_fastest_lap(results, winner, names, &mut sentences, &mut moments);
    add_incident_and_dnf_summary(results, incidents, names, &mut sentences, &mut moments);

    moments.sort_by_key(|(lap, order, _)| (*lap, *order));
    let moments = moments
        .into_iter()
        .take(MAX_MOMENTS)
        .map(|(_, _, m)| m)
        .collect();

    RaceReport {
        summary: sentences.join(" "),
        moments,
    }
}

fn name_of<S: BuildHasher>(names: &HashMap<i64, String, S>, id: i64) -> Cow<'_, str> {
    names.get(&id).map_or_else(
        || Cow::Owned(format!("Driver #{id}")),
        |s| Cow::Borrowed(s.as_str()),
    )
}

enum Margin {
    Close(String),
    Dominant(String),
    Normal(String),
}

impl Margin {
    fn gap(&self) -> &str {
        match self {
            Self::Close(gap) | Self::Dominant(gap) | Self::Normal(gap) => gap,
        }
    }
}

fn classify_margin(winner: &RaceResult, runner_up: &RaceResult) -> Option<Margin> {
    if runner_up.status == EntryStatus::Dnf {
        return None;
    }
    let laps_down = winner.laps_done - runner_up.laps_done;
    if let Ok(down) = usize::try_from(laps_down)
        && down > 0
    {
        return Some(Margin::Dominant(plural(down, "lap", "laps")));
    }
    let gap_ms = runner_up.race_time_ms?.as_millis() - winner.race_time_ms?.as_millis();
    if gap_ms <= 0 {
        return None;
    }
    let centis = (gap_ms + 5) / 10;
    let gap = if centis < 6_000 {
        format!("{}.{:02}s", centis / 100, centis % 100)
    } else {
        let mins = centis / 6_000;
        let rem = centis % 6_000;
        format!("{mins}m {:02}.{:02}s", rem / 100, rem % 100)
    };
    Some(if gap_ms <= 1_500 {
        Margin::Close(gap)
    } else if gap_ms >= 10_000 {
        Margin::Dominant(gap)
    } else {
        Margin::Normal(gap)
    })
}

fn add_victory_sentences<S: BuildHasher>(
    results: &[RaceResult],
    winner: Option<&RaceResult>,
    names: &HashMap<i64, String, S>,
    sentences: &mut Vec<String>,
) {
    if let [sole] = results {
        sentences.push(format!(
            "{} completed a solo {}-lap run in the {}.",
            name_of(names, sole.player_id),
            sole.laps_done,
            sole.vehicle_name
        ));
        return;
    }

    let Some(win) = winner else {
        return;
    };
    let runner_up = results.iter().find(|r| r.finish_position == Some(2));
    let win_name = name_of(names, win.player_id);
    let p2_name = runner_up.map(|p2| name_of(names, p2.player_id));
    let margin = runner_up.and_then(|p2| classify_margin(win, p2));

    let victory = match (win.grid_position, p2_name.as_deref(), margin.as_ref()) {
        (Some(1), Some(p2), Some(Margin::Close(gap))) => {
            format!("{win_name} held off {p2} from pole to win by {gap}.")
        }
        (Some(1), Some(p2), Some(Margin::Dominant(gap))) => {
            format!("{win_name} dominated from pole, winning by {gap} over {p2}.")
        }
        (Some(1), Some(p2), Some(Margin::Normal(gap))) => {
            format!("{win_name} converted pole into victory, finishing {gap} ahead of {p2}.")
        }
        (Some(grid), Some(p2), Some(m)) if grid > 1 => {
            format!(
                "{win_name} climbed from P{grid} on the grid to win by {} over {p2}.",
                m.gap()
            )
        }
        (Some(grid), Some(p2), None) if grid > 1 => {
            format!("{win_name} climbed from P{grid} on the grid to win ahead of {p2}.")
        }
        (_, Some(p2), Some(m)) => format!("{win_name} won by {} over {p2}.", m.gap()),
        (_, Some(p2), None) => format!("{win_name} took the win ahead of {p2}."),
        _ => format!("{win_name} won the race in the {}.", win.vehicle_name),
    };
    sentences.push(victory);

    let mut class_winners: BTreeMap<&str, &RaceResult> = BTreeMap::new();
    for row in results {
        if let (Some(cls), Some(1)) = (row.class.as_deref(), row.class_position) {
            class_winners.entry(cls).or_insert(row);
        }
    }
    if class_winners.len() > 1 {
        let others: Vec<String> = class_winners
            .into_iter()
            .filter(|(_, r)| r.player_id != win.player_id)
            .map(|(cls, r)| format!("{} took {cls}", name_of(names, r.player_id)))
            .collect();
        if !others.is_empty() {
            sentences.push(format!("In class action, {}.", join_list(&others)));
        }
    }
}

fn add_mover_and_fastest_lap<S: BuildHasher>(
    results: &[RaceResult],
    winner: Option<&RaceResult>,
    names: &HashMap<i64, String, S>,
    sentences: &mut Vec<String>,
    moments: &mut Vec<OrderedMoment>,
) {
    if results.len() > 1
        && let Some((mover, grid, fin, gain)) = results
            .iter()
            .filter_map(|r| {
                let grid = r.grid_position?;
                let fin = r.finish_position?;
                let gained = grid - fin;
                (gained >= 3).then_some((r, grid, fin, gained))
            })
            .max_by_key(|(_, _, fin, gained)| (*gained, std::cmp::Reverse(*fin)))
        && winner.is_none_or(|w| w.player_id != mover.player_id)
    {
        let text = format!(
            "{} was the biggest mover, gaining {gain} places from P{grid} to P{fin}.",
            name_of(names, mover.player_id)
        );
        sentences.push(text.clone());
        push_moment(
            moments,
            i32::MAX - 1,
            2,
            None,
            RaceMomentKind::Highlight,
            text,
        );
    }

    if let Some((fl, ms)) = results
        .iter()
        .filter_map(|r| Some((r, r.best_lap_ms?)))
        .min_by_key(|(_, ms)| ms.as_millis())
    {
        let lap_str = format_lap_time(ms);
        let lap_num = fl.best_lap_number.map(i32::from);
        let fl_text = match lap_num {
            Some(n) => format!(
                "{} set the fastest lap at {lap_str} on lap {n}.",
                name_of(names, fl.player_id)
            ),
            None => format!(
                "{} set the fastest lap at {lap_str}.",
                name_of(names, fl.player_id)
            ),
        };
        if results.len() > 1 {
            sentences.push(fl_text.clone());
        }
        push_moment(
            moments,
            lap_num.unwrap_or(i32::MAX - 2),
            1,
            lap_num,
            RaceMomentKind::FastestLap,
            fl_text,
        );
    }
}

fn add_contact_moments<S: BuildHasher>(
    contacts: &[DedupedContact],
    names: &HashMap<i64, String, S>,
    moments: &mut Vec<OrderedMoment>,
) {
    for contact in contacts {
        let speed = contact.closing_speed.unwrap_or(0.0);
        if speed < CONTACT_HEAVY_MPS && contacts.len() > 3 {
            continue;
        }
        let severity = if speed >= CONTACT_HEAVY_MPS {
            "Heavy contact"
        } else if speed >= CONTACT_LIGHT_MPS {
            "Contact"
        } else {
            "Light contact"
        };
        let a = name_of(names, contact.driver_a);
        let text = match contact.driver_b {
            Some(b) => format!("{severity} between {a} and {}.", name_of(names, b)),
            None => format!("{severity} involving {a}."),
        };
        push_moment(
            moments,
            contact.lap.unwrap_or(0),
            0,
            contact.lap,
            RaceMomentKind::Contact,
            text,
        );
    }
}

fn add_dnf_moments<S: BuildHasher>(
    results: &[RaceResult],
    names: &HashMap<i64, String, S>,
    moments: &mut Vec<OrderedMoment>,
) -> usize {
    let mut dnf_count = 0usize;
    for dnf in results.iter().filter(|r| r.status == EntryStatus::Dnf) {
        dnf_count += 1;
        let text = if let Ok(laps) = usize::try_from(dnf.laps_done)
            && laps > 0
        {
            format!(
                "{} retired after {}.",
                name_of(names, dnf.player_id),
                plural(laps, "lap", "laps")
            )
        } else {
            format!("{} retired on lap 1.", name_of(names, dnf.player_id))
        };
        let lap = dnf.laps_done.max(1);
        push_moment(moments, lap, 1, Some(lap), RaceMomentKind::Retirement, text);
    }
    dnf_count
}

fn add_incident_and_dnf_summary<S: BuildHasher>(
    results: &[RaceResult],
    incidents: &[incident::Model],
    names: &HashMap<i64, String, S>,
    sentences: &mut Vec<String>,
    moments: &mut Vec<OrderedMoment>,
) {
    let deduped_contacts = dedup_collisions(incidents);
    add_contact_moments(&deduped_contacts, names, moments);
    let mut yellow_count = 0usize;
    let mut penalty_count = 0usize;
    let mut yield_count = 0usize;

    for inc in incidents {
        match inc.kind {
            IncidentKind::YellowFlag => {
                yellow_count += 1;
                push_moment(
                    moments,
                    inc.lap.unwrap_or(0),
                    0,
                    inc.lap,
                    RaceMomentKind::YellowFlag,
                    format!(
                        "{} brought out a yellow flag.",
                        name_of(names, inc.player_id)
                    ),
                );
            }
            IncidentKind::Penalty => {
                penalty_count += 1;
                push_moment(
                    moments,
                    inc.lap.unwrap_or(0),
                    0,
                    inc.lap,
                    RaceMomentKind::Penalty,
                    format!("{} received a penalty.", name_of(names, inc.player_id)),
                );
            }
            IncidentKind::BlueFlagYield => yield_count += 1,
            IncidentKind::Collision
            | IncidentKind::BlueFlag
            | IncidentKind::ObjectHit
            | IncidentKind::TeleportToPits => {}
        }
    }

    let dnf_count = add_dnf_moments(results, names, moments);

    if results.len() > 1 {
        let parts: Vec<String> = [
            (deduped_contacts.len(), "contact", "contacts"),
            (yellow_count, "yellow flag", "yellow flags"),
            (penalty_count, "penalty", "penalties"),
            (dnf_count, "retirement", "retirements"),
        ]
        .into_iter()
        .filter(|(count, _, _)| *count > 0)
        .map(|(count, one, many)| plural(count, one, many))
        .collect();

        if parts.is_empty() {
            sentences.push("It was a clean race with no reported incidents.".to_string());
        } else {
            sentences.push(format!("The race featured {}.", join_list(&parts)));
        }
    }

    if yield_count > 0 {
        push_moment(
            moments,
            i32::MAX,
            3,
            None,
            RaceMomentKind::Yield,
            format!(
                "{} cleanly observed under blue flags.",
                plural(yield_count, "yield", "yields")
            ),
        );
    }
}

struct DedupedContact {
    driver_a: i64,
    driver_b: Option<i64>,
    lap: Option<i32>,
    occurred_at: OffsetDateTime,
    closing_speed: Option<f32>,
}

fn dedup_collisions(incidents: &[incident::Model]) -> Vec<DedupedContact> {
    let window_secs = CONTACT_MERGE_WINDOW.as_secs_f64();
    let mut out: Vec<DedupedContact> = Vec::new();
    for inc in incidents
        .iter()
        .filter(|i| i.kind == IncidentKind::Collision)
    {
        let (a, b) = match inc.other_player_id {
            Some(other) if other < inc.player_id => (other, Some(inc.player_id)),
            other => (inc.player_id, other),
        };
        let existing = out.iter_mut().rev().find(|prev| {
            prev.driver_a == a
                && prev.driver_b == b
                && (inc.occurred_at - prev.occurred_at).as_seconds_f64().abs() <= window_secs
        });
        if let Some(prev) = existing {
            prev.closing_speed = match (prev.closing_speed, inc.closing_speed) {
                (Some(x), Some(y)) => Some(x.max(y)),
                (x, y) => x.or(y),
            };
            prev.occurred_at = inc.occurred_at;
            if prev.lap.is_none() {
                prev.lap = inc.lap;
            }
        } else {
            out.push(DedupedContact {
                driver_a: a,
                driver_b: b,
                lap: inc.lap,
                occurred_at: inc.occurred_at,
                closing_speed: inc.closing_speed,
            });
        }
    }
    out
}

fn format_lap_time(ms: Milliseconds) -> String {
    let formatted = ms.to_string();
    if let Some(stripped) = formatted.strip_prefix("0:") {
        stripped.to_owned()
    } else {
        formatted
    }
}

fn plural(count: usize, one: &str, many: &str) -> String {
    if count == 1 {
        format!("{count} {one}")
    } else {
        format!("{count} {many}")
    }
}

fn join_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [a] => a.clone(),
        [a, b] => format!("{a} and {b}"),
        [rest @ .., last] => format!("{}, and {last}", rest.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use insim::core::vehicle::Vehicle;
    use lfsplanet_core::vehicle_id::VehicleId;
    use time::Duration;

    use super::*;

    fn result(player_id: i64, grid: Option<i16>, finish: Option<i16>) -> RaceResult {
        RaceResult {
            player_id,
            vehicle_id: VehicleId(Vehicle::Xrg),
            vehicle_name: "XR GT".into(),
            zinc_vehicle_id: Some("xrg".into()),
            class: None,
            class_position: None,
            grid_position: grid,
            status: if finish.is_some() {
                EntryStatus::Finished
            } else {
                EntryStatus::Dnf
            },
            finish_position: finish,
            race_time_ms: finish
                .map(|pos| Milliseconds::from_millis(240_000 + i64::from(pos) * 500)),
            best_lap_ms: Some(Milliseconds::from_millis(79_500 + player_id * 100)),
            best_lap_number: Some(2),
            laps_done: 3,
            pit_stops: 0,
            points: 0,
            safety_delta: 0,
            safety_after: 250,
        }
    }

    fn collision(
        id: i64,
        player_id: i64,
        other_player_id: Option<i64>,
        at: OffsetDateTime,
        speed: f32,
        lap: Option<i32>,
    ) -> incident::Model {
        incident::Model {
            id,
            round_id: 1,
            player_id,
            other_player_id,
            kind: IncidentKind::Collision,
            lap,
            occurred_at: at,
            closing_speed: Some(speed),
            detail: None,
        }
    }

    #[test]
    fn solo_run_formats_singular_lap_compound() {
        let names = HashMap::from([(1, "Amy".into())]);
        let report = build_race_report(&[result(1, Some(1), Some(1))], &[], &names);
        assert_eq!(
            report.summary,
            "Amy completed a solo 3-lap run in the XR GT."
        );
        assert_eq!(report.moments.len(), 1);
        assert_eq!(report.moments[0].kind, RaceMomentKind::FastestLap);
        assert!(report.moments[0].text.contains("1:19.600"));
    }

    #[test]
    fn close_pole_win_biggest_mover_and_clean_summary() {
        let names = HashMap::from([
            (1, "Amy".into()),
            (2, "Ben".into()),
            (3, "Cat".into()),
            (4, "Dan".into()),
            (5, "Eve".into()),
        ]);
        let results = vec![
            result(1, Some(1), Some(1)),
            result(2, Some(2), Some(2)),
            result(5, Some(5), Some(3)),
            result(3, Some(3), Some(4)),
            result(4, Some(4), Some(5)),
        ];
        // Make Eve climb 3 places (P6 -> P3)
        let mut results = results;
        results[2].grid_position = Some(6);
        let report = build_race_report(&results, &[], &names);
        assert!(
            report
                .summary
                .contains("Amy held off Ben from pole to win by 0.50s.")
        );
        assert!(
            report
                .summary
                .contains("Eve was the biggest mover, gaining 3 places from P6 to P3.")
        );
        assert!(
            report
                .summary
                .contains("It was a clean race with no reported incidents.")
        );
    }

    #[test]
    fn collision_dedup_merges_within_window_and_uses_safety_thresholds() {
        let names = HashMap::from([(1, "Amy".into()), (2, "Ben".into())]);
        let results = vec![result(1, Some(1), Some(1)), result(2, Some(2), Some(2))];
        let t0 = OffsetDateTime::UNIX_EPOCH + Duration::seconds(60);
        let incidents = vec![
            collision(1, 1, Some(2), t0, 2.0, None),
            // Reverse driver order within CONTACT_MERGE_WINDOW: should merge and keep peak speed + lap
            collision(2, 2, Some(1), t0 + Duration::seconds(2), 6.0, Some(2)),
        ];
        let report = build_race_report(&results, &incidents, &names);
        let contacts: Vec<_> = report
            .moments
            .iter()
            .filter(|m| m.kind == RaceMomentKind::Contact)
            .collect();
        assert_eq!(contacts.len(), 1);
        assert_eq!(contacts[0].lap, Some(2));
        assert_eq!(contacts[0].text, "Heavy contact between Amy and Ben.");
        assert!(report.summary.contains("The race featured 1 contact."));
    }
}
