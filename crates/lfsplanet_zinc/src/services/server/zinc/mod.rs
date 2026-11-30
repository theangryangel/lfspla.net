//! ZINC's rules: points for clean, confirmed results, yellow flags and
//! collisions counted while racing, and cars unlocked by points.
//!
//! Only currently connected players are kept in memory; driver records, `!rank`
//! and `!top` are loaded on demand from PostgreSQL via `Effects::keyed_task`.

mod events;
mod join;
pub(crate) mod licence;
mod race;
mod scoring;
mod tyres;

use std::{collections::HashMap, num::NonZeroU8};

use insim::{
    identifiers::{ConnectionId, PlayerId},
    insim::{JrrAction, PlayerType},
};
use insim_extra::{
    chat::ChatCommand,
    kitcar::{
        Context, Effects,
        director::{Combo, DirectorCommand},
        input::{Started, Stopping},
        services::{
            motd::MotdCommand,
            router::{Caller, Router},
        },
    },
    world::{
        World,
        event::{Connected, Disconnected},
        race::FinishStatus,
    },
};

use self::{
    join::{PendingJoin, jrr_reply},
    licence::{Driver, Ladder, format_with_cars},
    race::{Incident, IncidentFeedback, Race},
};
use super::{
    rotation::ZincComboMeta,
    store::Store,
    ui::{
        self,
        rank::{RankView, Standing},
        top::{PER_PAGE, TopPage, TopView},
    },
};
use crate::{safety::format_rating, services::record::DriverName};

#[derive(Debug, Clone, ChatCommand)]
pub(crate) enum Cmd {
    /// Your stats and rank, in a panel. Again to close.
    Stats,
    /// The leaderboard, a page at a time. Again to close.
    Top,
    /// Your rank, in a panel. Again to close.
    Rank,
    /// List the commands.
    Help,
    /// Move on to the next track now.
    #[chat(admin)]
    Rotate,
    /// Show XP rate, or set it with !xp rate <1-255> (1 = normal, 2 = double).
    #[chat(admin)]
    Xp {
        action: Option<String>,
        rate: Option<NonZeroU8>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum LoadTask {
    Driver(ConnectionId),
    Rank(ConnectionId),
    Top(ConnectionId),
}

/// Live ZINC state: only currently connected players and the active race.
#[derive(Debug)]
pub(crate) struct Zinc {
    ladder: Ladder,
    store: Store,
    connected: HashMap<ConnectionId, Driver>,
    /// Join requests waiting for a player's connect lookup to finish.
    pending_joins: HashMap<ConnectionId, PendingJoin>,
    /// Latest setup per active car, shared by race recording and tyre checks.
    player_setups: HashMap<PlayerId, insim::insim::Npl>,
    race: Option<Race>,
    /// Rate for future races; reset to normal when ZINC starts.
    xp_rate: u8,
    rank_open: HashMap<ConnectionId, RankView>,
    top_open: HashMap<ConnectionId, TopView>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Panel {
    Rank,
    Top,
}

#[derive(Debug, Clone)]
pub(crate) enum Msg {
    Close(Panel, ConnectionId),
    DriverLoaded {
        ucid: ConnectionId,
        uname: String,
        existing: bool,
        result: Result<Driver, String>,
    },
    RankLoaded {
        ucid: ConnectionId,
        result: Result<Standing, String>,
    },
    TopPage(ConnectionId, usize),
    TopLoaded {
        ucid: ConnectionId,
        result: Result<TopPage, String>,
    },
}

impl Zinc {
    fn load_connecting_driver(
        &mut self,
        ucid: ConnectionId,
        uname: &str,
        pname: &str,
        existing: bool,
    ) -> Effects<Msg> {
        let driver_name = DriverName {
            uname: uname.to_owned(),
            pname: pname.to_owned(),
        };
        if !self.store.has_database() {
            let driver = Driver::default();
            let _ = self.connected.insert(ucid, driver);
            return self.welcome(ucid, uname, driver, existing);
        }
        let store = self.store.clone();
        let uname = uname.to_owned();
        Effects::new().keyed_task(LoadTask::Driver(ucid), async move {
            let result = store
                .load_driver(&driver_name)
                .await
                .map_err(|error| format!("{error:#}"));
            Msg::DriverLoaded {
                ucid,
                uname,
                existing,
                result,
            }
        })
    }

    fn welcome(
        &self,
        ucid: ConnectionId,
        uname: &str,
        driver: Driver,
        existing: bool,
    ) -> Effects<Msg> {
        tracing::info!(
            uname,
            points = driver.points,
            cars = %driver.car_list(&self.ladder),
            "driver connected"
        );
        if existing {
            return Effects::none();
        }
        let prefix = format!(
            "^7ZINC: ^2{} point(s)^7, SR ^6{}^7, cars: ^3",
            driver.points,
            format_rating(driver.safety_rating),
        );
        Effects::new().message(
            format_with_cars(&prefix, driver, &self.ladder, "^7 - type !help"),
            ucid,
        )
    }

    pub(crate) fn new(ladder: Ladder) -> Self {
        Self {
            ladder,
            store: Store::default(),
            connected: HashMap::new(),
            pending_joins: HashMap::new(),
            player_setups: HashMap::new(),
            race: None,
            xp_rate: 1,
            rank_open: HashMap::new(),
            top_open: HashMap::new(),
        }
    }

    pub(crate) fn with_store(mut self, store: Store) -> Self {
        self.store = store;
        self
    }

    pub(crate) fn ladder(&self) -> &Ladder {
        &self.ladder
    }

    /// A connected driver's record, or a fresh one if not yet loaded.
    pub(crate) fn driver(&self, ucid: ConnectionId) -> Driver {
        self.connected.get(&ucid).copied().unwrap_or_default()
    }

    pub(crate) fn rank_view(&self, ucid: ConnectionId) -> Option<&RankView> {
        self.rank_open.get(&ucid)
    }

    pub(crate) fn top_view(&self, ucid: ConnectionId) -> Option<&TopView> {
        self.top_open.get(&ucid)
    }

    #[cfg(test)]
    pub(crate) fn set_connected(&mut self, ucid: ConnectionId, points: u32) {
        self.connected.entry(ucid).or_default().points = points;
    }

    /// The connection of a human still racing as `plid`: in a race, and not
    /// yet finished. Yellows and collisions only count against them.
    fn racer(world: &World, plid: PlayerId) -> Option<ConnectionId> {
        let racing = world
            .session()
            .is_some_and(insim_extra::world::game::SessionKind::is_race)
            && world
                .entrant_by_plid(plid)
                .is_some_and(|entrant| matches!(entrant.status, FinishStatus::Racing));
        if !racing {
            return None;
        }
        let player = world.player(plid)?;
        if player.ptype.contains(PlayerType::AI) {
            return None;
        }
        Some(world.connection(player.ucid)?.ucid)
    }

    fn incident(
        &mut self,
        world: &World,
        plid: PlayerId,
        incident: Incident,
    ) -> Option<IncidentFeedback> {
        self.race
            .as_mut()
            .and_then(|race| race.incident(world, plid, incident))
    }

    fn load_top_page(&mut self, ucid: ConnectionId, page: usize) -> Effects<Msg> {
        let _ = self.top_open.insert(ucid, TopView::Loading { page });
        let store = self.store.clone();
        Effects::new().keyed_task(LoadTask::Top(ucid), async move {
            let result = store
                .load_top(page, PER_PAGE)
                .await
                .map_err(|error| format!("{error:#}"));
            Msg::TopLoaded { ucid, result }
        })
    }
}

/// The director's active combo, if it matches the track currently loaded.
pub(crate) fn active_combo<'a>(cx: &'a Context<'_>) -> Option<&'a Combo> {
    cx.director()
        .and_then(|director| director.combo)
        .filter(|combo| Some(combo.track) == cx.world().track())
}

fn active_combo_meta<'a>(cx: &'a Context<'_>) -> Option<&'a ZincComboMeta> {
    active_combo(cx).and_then(|combo| combo.extension::<ZincComboMeta>())
}

pub(crate) fn router(zinc: Zinc) -> Router<Zinc, Msg> {
    Router::<_, Msg>::with_messages(zinc)
        .on(started)
        .on(stopping)
        .on(joined)
        .on(left)
        .on(join::car_selected)
        .on(join::join_request)
        .on(tyres::pit)
        .on(tyres::left)
        .on(events::result)
        .on(events::flagged)
        .on(events::collided)
        .on(events::object_hit)
        .on(events::session_started)
        .on(events::session_ended)
        .on(events::race_event)
        .on_msg(message)
        .commands(command)
        .view(ui::view)
}

/// Load any connections already in `world` when ZINC starts (covers startup
/// races where `Connected { existing: true }` arrived before registration).
#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "Router::on passes inputs by reference"
)]
fn started(zinc: &mut Zinc, _: &Started, cx: &Context<'_>) -> Effects<Msg> {
    let mut effects = Effects::none();
    for conn in cx.world().connections() {
        if conn.uname.is_empty() || zinc.connected.contains_key(&conn.ucid) {
            continue;
        }
        effects =
            effects.and(zinc.load_connecting_driver(conn.ucid, &conn.uname, &conn.pname, true));
    }
    effects.and(zinc.recheck_tyres(cx))
}

/// Flush any in-progress race that already has results before disconnecting.
#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "Router::on passes inputs by reference"
)]
fn stopping(zinc: &mut Zinc, _: &Stopping, cx: &Context<'_>) -> Effects<Msg> {
    zinc.finish_race(cx.world())
}

/// Load a connecting driver's record on demand, then greet them.
fn joined(zinc: &mut Zinc, event: &Connected, _: &Context<'_>) -> Effects<Msg> {
    let ucid = event.info.ucid;
    let _ = zinc.connected.remove(&ucid);
    let _ = zinc.pending_joins.remove(&ucid);
    if event.info.uname.is_empty() {
        return Effects::none();
    }
    zinc.load_connecting_driver(ucid, &event.info.uname, &event.info.pname, event.existing)
}

fn left(zinc: &mut Zinc, event: &Disconnected, _: &Context<'_>) -> Effects<Msg> {
    let ucid = event.ucid;
    let _ = zinc.connected.remove(&ucid);
    let _ = zinc.pending_joins.remove(&ucid);
    let _ = zinc.rank_open.remove(&ucid);
    let _ = zinc.top_open.remove(&ucid);
    Effects::new()
        .cancel(LoadTask::Driver(ucid))
        .cancel(LoadTask::Rank(ucid))
        .cancel(LoadTask::Top(ucid))
}

fn message(zinc: &mut Zinc, msg: Msg, cx: &Context<'_>) -> Effects<Msg> {
    match msg {
        Msg::Close(Panel::Rank, ucid) => {
            let _ = zinc.rank_open.remove(&ucid);
            Effects::new().cancel(LoadTask::Rank(ucid))
        }
        Msg::Close(Panel::Top, ucid) => {
            let _ = zinc.top_open.remove(&ucid);
            Effects::new().cancel(LoadTask::Top(ucid))
        }
        Msg::DriverLoaded {
            ucid,
            uname,
            existing,
            result,
        } => {
            let still_same = cx
                .world()
                .connection(ucid)
                .is_some_and(|conn| conn.uname.eq_ignore_ascii_case(&uname));
            if !still_same {
                return Effects::none();
            }
            match result {
                Ok(driver) => {
                    let _ = zinc.connected.insert(ucid, driver);
                    let mut effects = zinc.welcome(ucid, &uname, driver, existing);
                    if let Some(pending) = zinc.pending_joins.remove(&ucid) {
                        effects = effects.and(zinc.check_licence(
                            ucid,
                            &uname,
                            &pending,
                            driver,
                            active_combo_meta(cx),
                        ));
                    }
                    effects.and(zinc.recheck_tyres(cx))
                }
                Err(error) => {
                    tracing::error!(%uname, %error, "failed to load driver");
                    if zinc.pending_joins.remove(&ucid).is_some() {
                        Effects::new()
                            .packet(jrr_reply(ucid, JrrAction::Reject))
                            .message(
                                "^1Could not load your licence right now - please try again",
                                ucid,
                            )
                    } else {
                        Effects::none()
                    }
                }
            }
        }
        Msg::RankLoaded { ucid, result } => {
            if let Some(slot) = zinc.rank_open.get_mut(&ucid) {
                *slot = match result {
                    Ok(standing) => RankView::Loaded(standing),
                    Err(error) => {
                        tracing::error!(?ucid, %error, "failed to load rank");
                        RankView::Error
                    }
                };
            }
            Effects::none()
        }
        Msg::TopPage(ucid, page) => {
            if zinc.top_open.contains_key(&ucid) {
                zinc.load_top_page(ucid, page)
            } else {
                Effects::none()
            }
        }
        Msg::TopLoaded { ucid, result } => {
            if let Some(slot) = zinc.top_open.get_mut(&ucid) {
                *slot = match result {
                    Ok(page) => TopView::Loaded(page),
                    Err(error) => {
                        tracing::error!(?ucid, %error, "failed to load standings");
                        TopView::Error
                    }
                };
            }
            Effects::none()
        }
    }
}

fn help() -> String {
    Cmd::COMMANDS
        .iter()
        .chain(MotdCommand::COMMANDS)
        .map(|c| {
            let admin = if c.admin() { " ^1(admin)" } else { "" };
            format!("^7!{c} ^8- {}{admin}", c.help())
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "the router hands each handler its caller"
)]
fn command(zinc: &mut Zinc, caller: Caller, cmd: Cmd, _: &Context<'_>) -> Effects<Msg> {
    match cmd {
        Cmd::Stats | Cmd::Rank => {
            if zinc.rank_open.remove(&caller.ucid).is_some() {
                return Effects::new().cancel(LoadTask::Rank(caller.ucid));
            }
            let _ = zinc.rank_open.insert(caller.ucid, RankView::Loading);
            let store = zinc.store.clone();
            let ladder = zinc.ladder.clone();
            let uname = caller.uname;
            let ucid = caller.ucid;
            Effects::new().keyed_task(LoadTask::Rank(ucid), async move {
                let result = store
                    .load_rank(&uname, &ladder)
                    .await
                    .map_err(|error| format!("{error:#}"));
                Msg::RankLoaded { ucid, result }
            })
        }
        Cmd::Top => {
            if zinc.top_open.remove(&caller.ucid).is_some() {
                return Effects::new().cancel(LoadTask::Top(caller.ucid));
            }
            zinc.load_top_page(caller.ucid, 0)
        }
        Cmd::Help => caller.reply(help()),
        Cmd::Xp { action, rate } => {
            if action
                .as_deref()
                .is_some_and(|action| !action.eq_ignore_ascii_case("rate"))
            {
                return caller.reply("^1Use !xp rate <1-255> (1 = normal, 2 = double)");
            }
            let Some(rate) = rate else {
                let current = zinc.race.as_ref().map_or_else(String::new, |race| {
                    format!("; current race: {}x", race.xp_rate)
                });
                return caller.reply(format!("^3XP rate: {}x{current}", zinc.xp_rate));
            };
            zinc.xp_rate = rate.get();
            tracing::info!(uname = %caller.uname, rate = rate.get(), "admin set XP rate");
            Effects::new().message(
                format!("^3XP rate set to {rate}x for races starting from now"),
                ConnectionId::ALL,
            )
        }
        Cmd::Rotate => {
            tracing::info!(uname = %caller.uname, "admin asked to rotate");
            caller
                .reply("^3Moving on to the next track")
                .director(DirectorCommand::Rotate)
        }
    }
}

#[cfg(test)]
mod tests;
