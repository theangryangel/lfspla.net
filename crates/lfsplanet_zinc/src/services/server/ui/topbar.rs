//! The topbar: a strip pinned to the top of every player's screen, saying
//! where the race is and where they stand.
//!
//! Drawn straight from ZINC's records, the [`World`] and the host's
//! `RaceDirector`, so it never needs syncing. The UI redraws when a countdown
//! ticks or the race display changes page.

use std::{
    convert::Infallible,
    time::{Duration, Instant},
};

use insim::{identifiers::ConnectionId, insim::RaceFlags};
use insim_extra::{
    kitcar::{
        Context,
        director::{Combo, RaceDirectorStatus},
    },
    ui::{self, Child, Component, Effects, Node, Ui},
    world::{
        World,
        game::SessionKind,
        race::{EntrantState, FinishStatus},
    },
};

use super::super::zinc::{
    Msg, Zinc, active_combo,
    licence::{Driver, Ladder},
};
use super::BUTTON_HEIGHT;

const STATUS_WIDTH: u16 = 30;
const LICENCE_WIDTH: u16 = 42;
const WIDTH: u16 = STATUS_WIDTH + LICENCE_WIDTH;

/// Render one player's status and any open round vote.
pub(crate) fn render(
    zinc: &Zinc,
    ucid: ConnectionId,
    cx: &Context<'_>,
    ui: &mut Ui<'_, Msg>,
) -> Node<Msg> {
    let mut topbar = ui::col([status_row(zinc, ucid, cx, ui)])
        .position_fixed()
        .top(0)
        .left((200 - WIDTH) / 2)
        .w(WIDTH);
    if let Some((round, deadline)) = zinc.vote_prompt(cx, ucid) {
        ui.redraw_at(deadline);
        topbar = topbar.with_child(vote_row(ucid, round));
    }
    topbar
}

fn vote_row(ucid: ConnectionId, round: time::OffsetDateTime) -> Node<Msg> {
    const CHOICE_WIDTH: u16 = 10;
    let style = ui::components::style::panel();
    ui::row([ui::text("Did you enjoy this round?", style)
        .flex_grow(1)
        .h(BUTTON_HEIGHT)])
    .with_children([(true, "^2Yes"), (false, "^1No")].map(|(up, label)| {
        ui::clickable(label, style, Msg::Vote { ucid, round, up })
            .w(CHOICE_WIDTH)
            .h(BUTTON_HEIGHT)
            .flex_shrink(0)
    }))
}

fn status_row(
    zinc: &Zinc,
    ucid: ConnectionId,
    cx: &Context<'_>,
    ui: &mut Ui<'_, Msg>,
) -> Node<Msg> {
    let driver = zinc.driver(ucid);
    let director = cx.director();
    if director.is_some_and(|director| director.loading) {
        return bar(
            "^3loading the next track".to_string(),
            points(driver),
            false,
        );
    }
    let world = cx.world();
    let finish = entry(ucid, world).map(|entrant| &entrant.status);
    let must_pit = matches!(world.session(), Some(SessionKind::Race { flags, .. }) if flags.contains(RaceFlags::MUST_PIT))
        && matches!(finish, Some(FinishStatus::Racing));
    let progress = match director.and_then(|director| round(director, ui)) {
        Some(Round::Countdown(status)) => return bar(status, points(driver), must_pit),
        Some(Round::Progress(progress)) => Some(progress),
        None => None,
    };
    let track = track_status(cx, finish);
    if !world.race_active() {
        return bar(track, points(driver), false);
    }
    let now = ui.now();
    ui.child(Child::with_props(
        RaceDisplay {
            track,
            progress,
            must_pit,
            ladder: zinc.ladder(),
            driver,
        },
        || RaceTicker { started_at: now },
    ))
}

fn bar<M>(status: String, licence: String, must_pit: bool) -> Node<M> {
    let status = if must_pit {
        format!("{status} ^8- ^3must pit")
    } else {
        status
    };
    let style = ui::components::style::panel();
    // Keep status buttons passive so mouse steering stays unobstructed.
    ui::row([
        ui::text(status, style).w(STATUS_WIDTH).h(BUTTON_HEIGHT),
        ui::text(licence, style).w(LICENCE_WIDTH).h(BUTTON_HEIGHT),
    ])
}

struct RaceDisplay<'a> {
    track: String,
    progress: Option<String>,
    must_pit: bool,
    ladder: &'a Ladder,
    driver: Driver,
}

struct RaceTicker {
    started_at: Instant,
}

impl Component for RaceTicker {
    type Msg = Infallible;
    type Out = ();
    type Props<'a> = RaceDisplay<'a>;

    fn update(&mut self, msg: Infallible) -> Effects<Infallible> {
        match msg {}
    }

    fn render(&self, display: RaceDisplay<'_>, ui: &mut Ui<'_, Infallible>) -> Node<Infallible> {
        const PAGE_SECONDS: u64 = 5;
        let elapsed = ui.now().saturating_duration_since(self.started_at);
        let page = elapsed.as_secs() / PAGE_SECONDS;
        ui.redraw_at(self.started_at + Duration::from_secs((page + 1) * PAGE_SECONDS));
        let (status, licence) = if page.is_multiple_of(2) {
            (display.track, points(display.driver))
        } else {
            (
                display.progress.unwrap_or(display.track),
                next_unlock(display.ladder, &display.driver),
            )
        };
        bar(status, licence, display.must_pit)
    }
}

enum Round {
    Progress(String),
    Countdown(String),
}

/// What the director does next. Countdowns ask `ui` to redraw as they tick.
fn round(director: RaceDirectorStatus<'_>, ui: &mut Ui<'_, Msg>) -> Option<Round> {
    let track = director.combo.map(|combo| combo.track);
    let upcoming = director.next;
    // Only worth naming if it's a different track.
    let next = upcoming
        .filter(|next| Some(next.track) != track)
        .map(Combo::display_name);
    let last_race = director.races.is_some_and(|(done, of)| done + 1 >= of);
    let restart_in = director.restart_at.map(|at| ui.countdown(at));
    match (restart_in, director.races) {
        (Some(secs), ..) => Some(Round::Countdown(match (last_race, upcoming, next) {
            (true, _, Some(next)) => format!("^3Track change: {next} in {secs}s"),
            (true, None, None) => format!("^3Track change in {secs}s"),
            _ => format!("^3Restart in {secs}s"),
        })),
        (None, Some((done, of))) => {
            let race = format!("^7race {} of {of}", (done + 1).min(of));
            Some(Round::Progress(match next {
                Some(next) if last_race => format!("{race} ^8- then ^7{next}"),
                _ => race,
            }))
        }
        (None, None) => None,
    }
}

fn points(driver: Driver) -> String {
    let suffix = if driver.points == 1 { "" } else { "s" };
    format!("^2{} pt{suffix}", driver.points)
}

/// The next rung's cars.
fn next_unlock(ladder: &Ladder, driver: &Driver) -> String {
    match driver.next_rung(ladder) {
        Some(rung) => {
            let cars: Vec<String> = rung
                .vehicles
                .iter()
                .map(|entry| {
                    match entry
                        .min_safety_rating
                        .filter(|&min| driver.safety_rating < min)
                    {
                        Some(min) => format!("{entry} (SR {})", crate::safety::format_rating(min)),
                        None => entry.to_string(),
                    }
                })
                .collect();
            let needed = rung.points_required.saturating_sub(driver.points);
            if needed <= 1 {
                format!("^8Next point: ^3{}", cars.join("; "))
            } else {
                format!("^8In {needed} points: ^3{}", cars.join("; "))
            }
        }
        None => "^2All points requirements met".to_string(),
    }
}

/// This player's entry in the current race: the one they're driving, or one
/// they finished before spectating.
fn entry(ucid: ConnectionId, world: &World) -> Option<&EntrantState> {
    world
        .players_of(ucid)
        .find_map(|player| world.entrant_by_plid(player.plid))
        .or_else(|| {
            world.entrants().find(|entrant| {
                matches!(entrant.status, FinishStatus::Finished { .. })
                    && entrant.drivers.last().is_some_and(|d| d.ucid == ucid)
            })
        })
}

fn track_status(cx: &Context<'_>, finish: Option<&FinishStatus>) -> String {
    let world = cx.world();
    let Some(track) = world.track() else {
        return "^8Waiting for the server".to_string();
    };
    let track = active_combo(cx).map_or_else(|| track.to_string(), Combo::display_name);
    match world.session() {
        None if cx.director().is_some_and(|director| !director.ready) => {
            return format!("^7{track} ^8- ^3setting up");
        }
        None => return format!("^7{track} ^8- ^7lobby, type ^3/ready"),
        Some(SessionKind::Race { .. }) => {}
        Some(_) => return format!("^7{track} ^8- ^7open session"),
    }
    let status = match finish {
        None => "^8spectating",
        Some(FinishStatus::Finished {
            result_num: Some(n),
            ..
        }) => return format!("^7{track} ^8- ^2finished P{}", u32::from(*n) + 1),
        Some(FinishStatus::Finished { .. }) => "^2finished",
        Some(FinishStatus::Dnf) => "^1retired",
        Some(FinishStatus::Racing) => return format!("^7{track}"),
    };
    format!("^7{track} ^8- {status}")
}
