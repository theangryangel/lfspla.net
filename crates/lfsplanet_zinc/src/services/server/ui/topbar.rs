//! The topbar: a strip pinned to the top of every player's screen, saying
//! where the race is and where they stand.
//!
//! Drawn straight from ZINC's records, the [`World`] and the host's
//! `RaceDirector`, so it never needs syncing. Countdowns ask the UI to redraw
//! each second while they run.

use insim::{
    identifiers::ConnectionId,
    insim::{RaceFlags, RaceLaps},
};
use insim_extra::{
    kitcar::{
        Context,
        director::{Combo, RaceDirectorStatus},
    },
    ui::{self, Node, Ui},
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

/// What one player's topbar says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Topbar {
    pub(crate) race: String,
    pub(crate) round: String,
    pub(crate) points: String,
    pub(crate) next: String,
}

impl Topbar {
    /// Countdowns ask `ui` to redraw when their numbers change.
    pub(crate) fn of(
        zinc: &Zinc,
        ucid: ConnectionId,
        cx: &Context<'_>,
        ui: &mut Ui<'_, Msg>,
    ) -> Self {
        let driver = zinc.driver(ucid);
        Self {
            race: race(ucid, cx),
            round: cx.director().map_or_default(|director| round(director, ui)),
            points: format!("^2{} pt{}", driver.points, plural(driver.points)),
            next: next_unlock(zinc.ladder(), &driver),
        }
    }

    pub(crate) fn render(self) -> Node<Msg> {
        let style = ui::components::style::panel();
        ui::row([ui::text(self.race, style).w(30).h(5)])
            .when(!self.round.is_empty(), |bar| {
                bar.with_child(ui::text(self.round, style).w(30).h(5))
            })
            .with_children([
                ui::text(self.points, style).w(12).h(5),
                ui::text(self.next, style).w(42).h(5),
                // Nothing here is clickable: a clickable button makes LFS show
                // the mouse cursor, which gets in the way of mouse steering.
                ui::text("^8!help", style).w(10).h(5),
            ])
            // Pinned to the window, whatever else the view draws.
            .position_fixed()
            .top(0)
            .left(0)
            .w(200)
            .justify_center()
    }
}

/// What the director does next. Countdowns ask `ui` to redraw as they tick.
fn round(director: RaceDirectorStatus<'_>, ui: &mut Ui<'_, Msg>) -> String {
    if director.loading {
        return "^3loading the next track".to_string();
    }
    let track = director.combo.map(|combo| combo.track);
    let upcoming = director.next;
    // Only worth naming if it's a different track.
    let next = upcoming
        .filter(|next| Some(next.track) != track)
        .map(Combo::display_name);
    let last_race = director.races.is_some_and(|(done, of)| done + 1 >= of);
    let restart_in = director.restart_at.map(|at| ui.countdown(at));
    match (restart_in, director.races) {
        (Some(secs), ..) => match (last_race, upcoming, next) {
            (true, _, Some(next)) => format!("^3Track change: {next} in {secs}s"),
            (true, None, None) => format!("^3Track change in {secs}s"),
            _ => format!("^3Restart in {secs}s"),
        },
        (None, Some((done, of))) => {
            let race = format!("^7race {} of {of}", (done + 1).min(of));
            match next {
                Some(next) if last_race => format!("{race} ^8- then ^7{next}"),
                _ => race,
            }
        }
        (None, None) => String::new(),
    }
}

fn plural(n: u32) -> &'static str {
    if n == 1 { "" } else { "s" }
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
                format!("^8Next point: ^3{}", cars.join(" "))
            } else {
                format!("^8In {needed} points: ^3{}", cars.join(" "))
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

fn race(ucid: ConnectionId, cx: &Context<'_>) -> String {
    let world = cx.world();
    let Some(track) = world.track() else {
        return "^8Waiting for the server".to_string();
    };
    let track = active_combo(cx).map_or_else(|| track.to_string(), Combo::display_name);
    let (laps, flags) = match world.session() {
        None if cx.director().is_some_and(|director| !director.ready) => {
            return format!("^7{track} ^8- ^3setting up");
        }
        None => return format!("^7{track} ^8- ^7lobby, type ^3/ready"),
        Some(SessionKind::Race { laps, flags }) => (laps, flags),
        Some(_) => return format!("^7{track} ^8- ^7open session"),
    };
    let progress = match entry(ucid, world) {
        None => "^8spectating".to_string(),
        Some(entrant) => match &entrant.status {
            FinishStatus::Finished {
                result_num: Some(n),
                ..
            } => format!("^2finished P{}", u32::from(*n) + 1),
            FinishStatus::Finished { .. } => "^2finished".to_string(),
            FinishStatus::Dnf => "^1retired".to_string(),
            FinishStatus::Racing => {
                let lap = entrant.laps_done + 1;
                let lap = match laps {
                    RaceLaps::Laps(total) => {
                        format!("^7lap {}/{total}", usize::from(lap).min(total))
                    }
                    _ => format!("^7lap {lap}"),
                };
                if flags.contains(RaceFlags::MUST_PIT) {
                    format!("{lap} ^8- ^3must pit")
                } else {
                    lap
                }
            }
        },
    };
    format!("^7{track} ^8- {progress}")
}
