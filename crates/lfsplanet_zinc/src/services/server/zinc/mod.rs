//! ZINC's rules: points for clean, confirmed results, yellow flags and
//! collisions counted while racing, and cars unlocked by points.
//!
//! Only currently connected players are kept in memory; driver records, `!rank`
//! and `!top` are loaded on demand from PostgreSQL via `Effects::keyed_task`.

mod cars;
mod events;
mod join;
pub(crate) mod licence;
mod race;
mod scoring;
mod tyres;

use std::{
    collections::{HashMap, HashSet},
    num::NonZeroU8,
};

use insim::{
    identifiers::{ConnectionId, PlayerId},
    insim::{JrrAction, Npl, PlayerType, TinyType},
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
    race::Race,
};
use super::{
    rotation::{DbRotation, ZincComboMeta},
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
    /// This venue's cars, setup restrictions, and licence requirements. Again to close.
    Cars,
    /// Your stats and rank, in a panel. Again to close.
    Stats,
    /// The leaderboard, a page at a time. Again to close.
    Top,
    /// Your rank, in a panel. Again to close.
    Rank,
    /// List the commands.
    Help,
    /// Move on to the next track now, or pick a specific combo with !rotate <id>.
    #[chat(admin)]
    Rotate { combo: Option<String> },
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
    Rotate,
}

/// Live ZINC state: only currently connected players and the active race.
#[derive(Debug)]
pub(crate) struct Zinc {
    ladder: Ladder,
    store: Store,
    rotation: Option<DbRotation>,
    connected: HashMap<ConnectionId, Driver>,
    /// Connections with an in-flight `LoadTask::Driver` lookup.
    loading_drivers: HashSet<ConnectionId>,
    /// Join requests waiting for a player's connect lookup to finish.
    pending_joins: HashMap<ConnectionId, PendingJoin>,
    /// Latest setup per active car, shared by race recording and tyre checks.
    player_setups: HashMap<PlayerId, insim::insim::Npl>,
    race: Option<Race>,
    /// Last combo id announced to chat so we announce each loaded venue once.
    announced_combo: Option<String>,
    /// Rate for future races; reset to normal when ZINC starts.
    xp_rate: u8,
    rank_open: HashMap<ConnectionId, RankView>,
    top_open: HashMap<ConnectionId, TopView>,
    cars_open: HashMap<ConnectionId, cars::CarsNavigation>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Panel {
    Cars,
    Rank,
    Top,
}

#[derive(Debug, Clone)]
pub(crate) enum Msg {
    DismissVote {
        ucid: ConnectionId,
        round: time::OffsetDateTime,
    },
    Vote {
        ucid: ConnectionId,
        round: time::OffsetDateTime,
        up: bool,
    },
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
    CarsNavigate(ConnectionId, super::ui::cars::CarsOut),
    TopLoaded {
        ucid: ConnectionId,
        result: Result<TopPage, String>,
    },
    PlayersLoaded(Result<Vec<Npl>, String>),
    RotateLoaded {
        ucid: ConnectionId,
        result: Result<(String, Combo), String>,
    },
}

fn map_err_string<T>(result: anyhow::Result<T>) -> Result<T, String> {
    result.map_err(|error| format!("{error:#}"))
}

impl Zinc {
    #[cfg(test)]
    pub(crate) fn round_vote(
        &self,
        world: &World,
        ucid: ConnectionId,
    ) -> Option<(time::OffsetDateTime, Option<bool>)> {
        self.race.as_ref()?.vote_view(world, ucid)
    }

    pub(crate) fn vote_prompt(
        &self,
        cx: &Context<'_>,
        ucid: ConnectionId,
    ) -> Option<(time::OffsetDateTime, Option<bool>, std::time::Instant)> {
        self.race.as_ref()?.vote_prompt(cx.world(), ucid, cx.now())
    }

    pub(super) fn load_connecting_driver(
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
        let _ = self.loading_drivers.insert(ucid);
        let store = self.store.clone();
        let uname = uname.to_owned();
        Effects::new().keyed_task(LoadTask::Driver(ucid), move |_| async move {
            let result = map_err_string(store.load_driver(&driver_name).await);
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
            rotation: None,
            connected: HashMap::new(),
            loading_drivers: HashSet::new(),
            pending_joins: HashMap::new(),
            player_setups: HashMap::new(),
            race: None,
            announced_combo: None,
            xp_rate: 1,
            rank_open: HashMap::new(),
            top_open: HashMap::new(),
            cars_open: HashMap::new(),
        }
    }

    pub(crate) fn with_store(mut self, store: Store) -> Self {
        self.store = store;
        self
    }

    pub(crate) fn with_rotation(mut self, rotation: DbRotation) -> Self {
        self.rotation = Some(rotation);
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

    fn close_panels(&mut self, ucid: ConnectionId) -> Effects<Msg> {
        let _ = self.cars_open.remove(&ucid);
        let _ = self.rank_open.remove(&ucid);
        let _ = self.top_open.remove(&ucid);
        Effects::new()
            .cancel(LoadTask::Rank(ucid))
            .cancel(LoadTask::Top(ucid))
    }

    fn driver_loaded(
        &mut self,
        ucid: ConnectionId,
        uname: &str,
        existing: bool,
        result: Result<Driver, String>,
        cx: &Context<'_>,
    ) -> Effects<Msg> {
        let _ = self.loading_drivers.remove(&ucid);
        let still_same = cx
            .world()
            .connection(ucid)
            .is_some_and(|conn| conn.uname.eq_ignore_ascii_case(uname));
        if !still_same {
            return Effects::none();
        }
        match result {
            Ok(driver) => {
                let _ = self.connected.insert(ucid, driver);
                let mut effects = self.welcome(ucid, uname, driver, existing);
                if let Some(pending) = self.pending_joins.remove(&ucid) {
                    if director_setting_up(cx) {
                        effects = effects
                            .packet(jrr_reply(ucid, JrrAction::Reject))
                            .message("^3Setting up, please wait...", ucid);
                    } else {
                        effects = effects.and(self.check_licence(
                            ucid,
                            uname,
                            &pending,
                            driver,
                            active_combo_meta(cx),
                        ));
                    }
                }
                effects.and(self.recheck_tyres(cx))
            }
            Err(error) => {
                tracing::error!(%uname, %error, "failed to load driver");
                if self.pending_joins.remove(&ucid).is_some() {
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

    fn load_top_page(&mut self, ucid: ConnectionId, page: usize) -> Effects<Msg> {
        let _ = self.top_open.insert(ucid, TopView::Loading { page });
        let store = self.store.clone();
        Effects::new().keyed_task(LoadTask::Top(ucid), move |_| async move {
            let result = map_err_string(store.load_top(page, PER_PAGE).await);
            Msg::TopLoaded { ucid, result }
        })
    }
}

/// Whether the race director is currently setting up or rotating a combo,
/// so players shouldn't be allowed onto the grid yet.
pub(super) fn director_setting_up(cx: &Context<'_>) -> bool {
    cx.director().is_some_and(|director| {
        director.loading || (!director.ready && cx.world().session().is_none())
    })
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
        .on(events::track_changed)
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
    effects
        .request_all(TinyType::Npl, |res: insim::Result<Vec<Npl>>| {
            Msg::PlayersLoaded(res.map_err(|err| err.to_string()))
        })
        .and(zinc.recheck_tyres(cx))
        .and(zinc.announce_venue_if_changed(cx))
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
    let _ = zinc.loading_drivers.remove(&ucid);
    let _ = zinc.pending_joins.remove(&ucid);
    if event.info.uname.is_empty() {
        return Effects::none();
    }
    zinc.load_connecting_driver(ucid, &event.info.uname, &event.info.pname, event.existing)
}

fn left(zinc: &mut Zinc, event: &Disconnected, _: &Context<'_>) -> Effects<Msg> {
    let ucid = event.ucid;
    let _ = zinc.connected.remove(&ucid);
    let _ = zinc.loading_drivers.remove(&ucid);
    let _ = zinc.pending_joins.remove(&ucid);
    zinc.close_panels(ucid).cancel(LoadTask::Driver(ucid))
}

fn message(zinc: &mut Zinc, msg: Msg, cx: &Context<'_>) -> Effects<Msg> {
    match msg {
        Msg::DismissVote { ucid, round } => {
            if let Some(race) = &mut zinc.race {
                race.dismiss_vote(cx.world(), ucid, round);
            }
            Effects::none()
        }
        Msg::Vote { ucid, round, up } => {
            if let Some(race) = &mut zinc.race {
                race.vote(cx.world(), ucid, round, up, cx.now());
            }
            Effects::none()
        }
        Msg::Close(Panel::Cars, ucid) => {
            let _ = zinc.cars_open.remove(&ucid);
            Effects::none()
        }
        Msg::CarsNavigate(ucid, action) => {
            zinc.cars_navigate(ucid, action, cx);
            Effects::none()
        }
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
        } => zinc.driver_loaded(ucid, &uname, existing, result, cx),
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
        Msg::PlayersLoaded(Ok(players)) => players
            .into_iter()
            .filter(|npl| npl.nump != 0)
            .fold(Effects::none(), |effects, npl| {
                effects.and(zinc.observe_setup(&npl, cx))
            }),
        Msg::PlayersLoaded(Err(error)) => {
            tracing::warn!(%error, "failed to load active player setups on startup");
            Effects::none()
        }
        Msg::RotateLoaded { ucid, result } => match result {
            Ok((combo_id, combo)) => Effects::new()
                .message(format!("^3Moving on to {combo_id}"), ucid)
                .director(DirectorCommand::Next(combo)),
            Err(error) => {
                tracing::warn!(?ucid, %error, "failed to load requested combo");
                Effects::new().message(format!("^1{error}"), ucid)
            }
        },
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
fn command(zinc: &mut Zinc, caller: Caller, cmd: Cmd, cx: &Context<'_>) -> Effects<Msg> {
    match cmd {
        Cmd::Cars => {
            if zinc.cars_open.remove(&caller.ucid).is_some() {
                return Effects::none();
            }
            if !zinc.connected.contains_key(&caller.ucid) {
                let mut effects =
                    caller.reply("^8Your licence is loading - try !cars again shortly");
                if zinc.store.has_database()
                    && !zinc.loading_drivers.contains(&caller.ucid)
                    && let Some(conn) = cx.world().connection(caller.ucid)
                    && !conn.uname.is_empty()
                {
                    effects = effects.and(zinc.load_connecting_driver(
                        caller.ucid,
                        &conn.uname,
                        &conn.pname,
                        true,
                    ));
                }
                return effects;
            }
            let effects = zinc.close_panels(caller.ucid);
            let _ = zinc
                .cars_open
                .insert(caller.ucid, cars::CarsNavigation::default());
            effects
        }
        Cmd::Stats | Cmd::Rank => {
            if zinc.rank_open.remove(&caller.ucid).is_some() {
                return Effects::new().cancel(LoadTask::Rank(caller.ucid));
            }
            let effects = zinc.close_panels(caller.ucid);
            let _ = zinc.rank_open.insert(caller.ucid, RankView::Loading);
            let store = zinc.store.clone();
            let ladder = zinc.ladder.clone();
            let uname = caller.uname;
            let ucid = caller.ucid;
            effects.keyed_task(LoadTask::Rank(ucid), move |_| async move {
                let result = map_err_string(store.load_rank(&uname, &ladder).await);
                Msg::RankLoaded { ucid, result }
            })
        }
        Cmd::Top => {
            if zinc.top_open.remove(&caller.ucid).is_some() {
                return Effects::new().cancel(LoadTask::Top(caller.ucid));
            }
            zinc.close_panels(caller.ucid)
                .and(zinc.load_top_page(caller.ucid, 0))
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
        Cmd::Rotate { combo } => match combo {
            None => {
                tracing::info!(uname = %caller.uname, "admin asked to rotate");
                caller
                    .reply("^3Moving on to the next track")
                    .director(DirectorCommand::Rotate)
            }
            Some(combo) => {
                let Some(rotation) = zinc.rotation.clone() else {
                    return caller.reply("^1Combo rotation is not connected to a database");
                };
                tracing::info!(
                    uname = %caller.uname,
                    combo = %combo,
                    "admin asked to rotate to combo"
                );
                let ucid = caller.ucid;
                Effects::new().keyed_task(LoadTask::Rotate, move |_| async move {
                    let result = map_err_string(rotation.load_combo(&combo).await);
                    Msg::RotateLoaded { ucid, result }
                })
            }
        },
    }
}

#[cfg(test)]
mod tests;
