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
    time::{Duration, Instant},
};

use insim::{
    identifiers::{ConnectionId, PlayerId},
    insim::{JrrAction, Npl, PlayerType, TinyType},
};
use insim_extra::{
    chat::ChatCommand,
    director::{DirectorCommand, DirectorPhase},
    kitcar::{
        Context, Effects,
        input::{Started, Stopping},
        services::router::{Caller, Router},
    },
    world::{
        World,
        event::{Connected, Disconnected, WorldReady},
        race::FinishStatus,
    },
};

use self::{
    join::{PendingJoin, jrr_reply},
    licence::{Driver, Ladder, format_with_cars},
    race::Race,
};
use super::{
    motd::Motd,
    rotation::{DbRotation, ZincCombo, ZincComboMeta, track_site},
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
    /// This venue's cars, setup restrictions, and licence requirements. Toggle with !cars or !track.
    #[chat(alias = "track")]
    Cars,
    /// Your stats and rank, in a panel. Again to close.
    Stats,
    /// The leaderboard, a page at a time. Again to close.
    Top,
    /// Your rank, in a panel. Again to close.
    Rank,
    /// Reopen the message of the day.
    Motd,
    /// Toggle a private preview of the in-game HUD and prompts.
    Uidebug,
    /// Open the clickable command guide. Again to close.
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

/// Delay before retrying an automatic combo rotation after a database error.
const ROTATION_RETRY_DELAY: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum LoadTask {
    Driver(ConnectionId),
    Rank(ConnectionId),
    Top(ConnectionId),
    Rotate,
    RetryRotate,
}

/// Live ZINC state: only currently connected players and the active race.
#[derive(Debug)]
pub(crate) struct Zinc {
    ladder: Ladder,
    store: Store,
    rotation: Option<DbRotation>,
    /// The combo currently applied to the director.
    active_combo: Option<ZincCombo>,
    /// Whether a rotation load is currently in flight.
    loading_combo: bool,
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
    dialogs: HashMap<ConnectionId, OpenDialog>,
    ui_previews: HashSet<ConnectionId>,
    /// Shared anchor instant for rotating HUD marquee slots.
    ui_epoch: Option<Instant>,
    /// Variant index shown in the garage topbar while a connection is in
    /// `CimMode::Garage` or `CimMode::CarSelect`.
    garage_ui: HashMap<ConnectionId, usize>,
    motd: Option<Motd>,
}

#[derive(Debug)]
pub(crate) enum OpenDialog {
    Help(Caller),
    Welcome(usize),
    Cars(cars::CarsNavigation),
    Rank(RankView),
    Top(TopView),
}

impl OpenDialog {
    fn panel(&self) -> Panel {
        match self {
            Self::Help(_) => Panel::Help,
            Self::Welcome(_) => Panel::Welcome,
            Self::Cars(_) => Panel::Cars,
            Self::Rank(_) => Panel::Rank,
            Self::Top(_) => Panel::Top,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Panel {
    Help,
    Welcome,
    Cars,
    Rank,
    Top,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GarageStep {
    Prev,
    Next,
}

#[derive(Debug, Clone)]
pub(crate) enum Msg {
    HelpCommand(ConnectionId, &'static str),
    HideUiPreview(ConnectionId),
    GarageVariant(ConnectionId, GarageStep),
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
    WelcomePage(ConnectionId, usize),
    TopPage(ConnectionId, usize),
    CarsNavigate(ConnectionId, super::ui::cars::CarsOut),
    ToggleCars(ConnectionId),
    TopLoaded {
        ucid: ConnectionId,
        result: Result<TopPage, String>,
    },
    PlayersLoaded(Result<Vec<Npl>, String>),
    RotateLoaded {
        ucid: Option<ConnectionId>,
        result: Result<ZincCombo, String>,
    },
    RetryRotate,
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

    fn toggle_cars(&mut self, ucid: ConnectionId, cx: &Context<'_>) -> Effects<Msg> {
        if self.cars_navigation(ucid).is_some() {
            return self.set_dialog(ucid, None);
        }
        if !self.connected.contains_key(&ucid) {
            let mut effects =
                Effects::new().message("^8Your licence is loading - try !cars again shortly", ucid);
            if self.store.has_database()
                && !self.loading_drivers.contains(&ucid)
                && let Some(conn) = cx.world().connection(ucid)
                && !conn.uname.is_empty()
            {
                effects =
                    effects.and(self.load_connecting_driver(ucid, &conn.uname, &conn.pname, true));
            }
            return effects;
        }
        self.set_dialog(
            ucid,
            Some(OpenDialog::Cars(cars::CarsNavigation::default())),
        )
    }

    fn toggle_ui_preview(&mut self, ucid: ConnectionId) -> Effects<Msg> {
        let text = if self.ui_previews.remove(&ucid) {
            "^8UI preview off"
        } else {
            let _ = self.ui_previews.insert(ucid);
            "^3UI preview on - !uidebug again to close; sample votes are not recorded"
        };
        Effects::new().message(text, ucid)
    }

    pub(crate) fn ui_preview(&self, ucid: ConnectionId) -> bool {
        self.ui_previews.contains(&ucid)
    }

    pub(crate) fn vote_prompt(
        &self,
        cx: &Context<'_>,
        ucid: ConnectionId,
    ) -> Option<(time::OffsetDateTime, std::time::Instant)> {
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
            active_combo: None,
            loading_combo: false,
            connected: HashMap::new(),
            loading_drivers: HashSet::new(),
            pending_joins: HashMap::new(),
            player_setups: HashMap::new(),
            race: None,
            announced_combo: None,
            xp_rate: 1,
            dialogs: HashMap::new(),
            ui_previews: HashSet::new(),
            ui_epoch: None,
            garage_ui: HashMap::new(),
            motd: None,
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

    pub(crate) fn with_motd(mut self, motd: Option<Motd>) -> Self {
        self.motd = motd;
        self
    }

    /// A connected driver's record, or a fresh one if not yet loaded.
    pub(crate) fn driver(&self, ucid: ConnectionId) -> Driver {
        self.connected.get(&ucid).copied().unwrap_or_default()
    }

    pub(crate) fn ladder(&self) -> &Ladder {
        &self.ladder
    }

    pub(crate) fn ui_epoch(&self) -> Option<Instant> {
        self.ui_epoch
    }

    fn toggle_help(&mut self, caller: Caller) -> Effects<Msg> {
        let ucid = caller.ucid;
        let dialog = if matches!(self.dialog(ucid), Some(OpenDialog::Help(_))) {
            None
        } else {
            Some(OpenDialog::Help(caller))
        };
        self.set_dialog(ucid, dialog)
    }

    pub(crate) fn dialog(&self, ucid: ConnectionId) -> Option<&OpenDialog> {
        self.dialogs.get(&ucid)
    }

    pub(crate) fn motd(&self) -> Option<&Motd> {
        self.motd.as_ref()
    }

    /// Whether ZINC or the director is currently loading or setting up a combo,
    /// so players shouldn't be allowed onto the grid yet.
    pub(crate) fn is_setting_up(&self, cx: &Context<'_>) -> bool {
        self.loading_combo || matches!(cx.director().phase, DirectorPhase::SettingUp)
    }

    /// The active combo, if it matches the track currently loaded.
    pub(crate) fn active_combo(&self, cx: &Context<'_>) -> Option<&ZincCombo> {
        self.active_combo
            .as_ref()
            .filter(|combo| Some(combo.config.track) == cx.world().track())
    }

    pub(super) fn active_combo_meta(&self, cx: &Context<'_>) -> Option<&ZincComboMeta> {
        self.active_combo(cx).map(|combo| &combo.meta)
    }

    #[cfg(test)]
    pub(crate) fn set_loading_combo(&mut self, loading: bool) {
        self.loading_combo = loading;
    }

    fn rotate_loaded(
        &mut self,
        ucid: Option<ConnectionId>,
        result: Result<ZincCombo, String>,
        cx: &Context<'_>,
    ) -> Effects<Msg> {
        self.loading_combo = false;
        match result {
            Ok(combo) => {
                let effects = ucid.map_or_else(Effects::none, |ucid| {
                    Effects::new().message(format!("^3Moving on to {}", combo.meta.combo_id), ucid)
                });
                effects.and(self.apply_combo(combo))
            }
            Err(error) => {
                tracing::warn!(?ucid, %error, "failed to load combo");
                if let Some(ucid) = ucid {
                    Effects::new().message(format!("^1{error}"), ucid)
                } else {
                    Effects::new().schedule(
                        LoadTask::RetryRotate,
                        cx.now() + ROTATION_RETRY_DELAY,
                        Msg::RetryRotate,
                    )
                }
            }
        }
    }

    fn apply_combo(&mut self, combo: ZincCombo) -> Effects<Msg> {
        self.loading_combo = false;
        let config = combo.config.clone();
        self.active_combo = Some(combo);
        Effects::new()
            .cancel(LoadTask::RetryRotate)
            .director(DirectorCommand::apply(config))
    }

    pub(super) fn rotate_now(&mut self, cx: &Context<'_>) -> Effects<Msg> {
        self.start_rotation(None, None, cx)
    }

    fn start_rotation(
        &mut self,
        combo: Option<String>,
        ucid: Option<ConnectionId>,
        cx: &Context<'_>,
    ) -> Effects<Msg> {
        let Some(rotation) = self.rotation.clone() else {
            return Effects::none();
        };
        self.loading_combo = true;
        let current_combo_id = self
            .active_combo
            .as_ref()
            .map(|active| active.meta.combo_id.clone());
        let current_site = self
            .active_combo
            .as_ref()
            .map(|active| track_site(active.config.track).to_owned());
        let player_count = i32::try_from(cx.world().connection_count()).unwrap_or(i32::MAX);
        Effects::new().cancel(LoadTask::RetryRotate).keyed_task(
            LoadTask::Rotate,
            move |_| async move {
                let result = map_err_string(match combo {
                    Some(id) => rotation.load_combo(&id).await,
                    None => {
                        rotation
                            .next_combo(current_combo_id, current_site, player_count)
                            .await
                    }
                });
                Msg::RotateLoaded { ucid, result }
            },
        )
    }

    fn clear_connection(&mut self, ucid: ConnectionId) {
        let _ = self.ui_previews.remove(&ucid);
        let _ = self.connected.remove(&ucid);
        let _ = self.loading_drivers.remove(&ucid);
        let _ = self.pending_joins.remove(&ucid);
        let _ = self.garage_ui.remove(&ucid);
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

    fn set_dialog(&mut self, ucid: ConnectionId, dialog: Option<OpenDialog>) -> Effects<Msg> {
        let previous = match dialog {
            Some(dialog) => self.dialogs.insert(ucid, dialog),
            None => self.dialogs.remove(&ucid),
        };
        match previous {
            Some(OpenDialog::Rank(_)) => Effects::new().cancel(LoadTask::Rank(ucid)),
            Some(OpenDialog::Top(_)) => Effects::new().cancel(LoadTask::Top(ucid)),
            _ => Effects::none(),
        }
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
                    if self.is_setting_up(cx) {
                        effects = effects
                            .packet(jrr_reply(ucid, JrrAction::Reject))
                            .message("^3Setting up, please wait...", ucid);
                    } else {
                        effects = effects.and(self.check_licence(
                            ucid,
                            uname,
                            &pending,
                            driver,
                            self.active_combo_meta(cx),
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
        let effects = self.set_dialog(ucid, Some(OpenDialog::Top(TopView::Loading { page })));
        let store = self.store.clone();
        effects.keyed_task(LoadTask::Top(ucid), move |_| async move {
            let result = map_err_string(store.load_top(page, PER_PAGE).await);
            Msg::TopLoaded { ucid, result }
        })
    }
}

pub(crate) fn router(zinc: Zinc) -> Router<Zinc, Msg> {
    Router::<_, Msg>::with_messages(zinc)
        .on(started)
        .on(world_ready)
        .on(stopping)
        .on(joined)
        .on(left)
        .on(join::car_selected)
        .on(join::interface_mode_changed)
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
        .on(events::message_out)
        .on(events::race_event)
        .on(events::director_event)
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
    let _ = zinc.ui_epoch.get_or_insert(cx.now());
    let mut effects = Effects::none();
    for conn in cx.world().connections() {
        if conn.uname.is_empty() || zinc.connected.contains_key(&conn.ucid) {
            continue;
        }
        effects =
            effects.and(zinc.load_connecting_driver(conn.ucid, &conn.uname, &conn.pname, true));
    }
    if zinc.active_combo.is_none() && !zinc.loading_combo && cx.world().track().is_some() {
        effects = effects.and(zinc.rotate_now(cx));
    }
    effects
        .request_all(TinyType::Npl, |res: insim::Result<Vec<Npl>>| {
            Msg::PlayersLoaded(res.map_err(|err| err.to_string()))
        })
        .and(zinc.recheck_tyres(cx))
}

/// Kick off the initial combo rotation once `World` has finished syncing
/// existing connections (so `min_players` sees the live player count).
#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "Router::on passes inputs by reference"
)]
fn world_ready(zinc: &mut Zinc, _: &WorldReady, cx: &Context<'_>) -> Effects<Msg> {
    if zinc.active_combo.is_none() && !zinc.loading_combo {
        zinc.rotate_now(cx)
    } else {
        Effects::none()
    }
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
fn joined(zinc: &mut Zinc, event: &Connected, cx: &Context<'_>) -> Effects<Msg> {
    let _ = zinc.ui_epoch.get_or_insert(cx.now());
    let ucid = event.info.ucid;
    zinc.clear_connection(ucid);
    let effects = if zinc.motd.is_some() && !ucid.local() {
        zinc.set_dialog(ucid, Some(OpenDialog::Welcome(0)))
    } else {
        Effects::none()
    };
    if event.info.uname.is_empty() {
        return effects;
    }
    effects.and(zinc.load_connecting_driver(
        ucid,
        &event.info.uname,
        &event.info.pname,
        event.existing,
    ))
}

fn left(zinc: &mut Zinc, event: &Disconnected, _: &Context<'_>) -> Effects<Msg> {
    let ucid = event.ucid;
    zinc.clear_connection(ucid);
    zinc.set_dialog(ucid, None).cancel(LoadTask::Driver(ucid))
}

fn message(zinc: &mut Zinc, msg: Msg, cx: &Context<'_>) -> Effects<Msg> {
    match msg {
        Msg::HelpCommand(ucid, name) => help_command(zinc, ucid, name, cx),
        Msg::HideUiPreview(ucid) => {
            let _ = zinc.ui_previews.remove(&ucid);
            Effects::none()
        }
        Msg::GarageVariant(ucid, step) => {
            zinc.step_garage_variant(ucid, step, cx);
            Effects::none()
        }
        Msg::Vote { ucid, round, up } => {
            if let Some(race) = &mut zinc.race {
                race.vote(cx.world(), ucid, round, up, cx.now());
            }
            Effects::none()
        }
        Msg::Close(panel, ucid)
            if zinc
                .dialog(ucid)
                .is_some_and(|dialog| dialog.panel() == panel) =>
        {
            zinc.set_dialog(ucid, None)
        }
        Msg::Close(..) => Effects::none(),
        Msg::CarsNavigate(ucid, action) => {
            zinc.cars_navigate(ucid, action, cx);
            Effects::none()
        }
        Msg::ToggleCars(ucid) => zinc.toggle_cars(ucid, cx),
        Msg::WelcomePage(ucid, page) => {
            if let Some(OpenDialog::Welcome(slot)) = zinc.dialogs.get_mut(&ucid) {
                *slot = page;
            }
            Effects::none()
        }
        Msg::DriverLoaded {
            ucid,
            uname,
            existing,
            result,
        } => zinc.driver_loaded(ucid, &uname, existing, result, cx),
        Msg::RankLoaded { ucid, result } => {
            if let Some(OpenDialog::Rank(slot @ RankView::Loading)) = zinc.dialogs.get_mut(&ucid) {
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
            if matches!(zinc.dialog(ucid), Some(OpenDialog::Top(_))) {
                zinc.load_top_page(ucid, page)
            } else {
                Effects::none()
            }
        }
        Msg::TopLoaded { ucid, result } => {
            if let Some(OpenDialog::Top(slot @ TopView::Loading { .. })) =
                zinc.dialogs.get_mut(&ucid)
            {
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
        Msg::RotateLoaded { ucid, result } => zinc.rotate_loaded(ucid, result, cx),
        Msg::RetryRotate if zinc.loading_combo => Effects::none(),
        Msg::RetryRotate => zinc.rotate_now(cx),
    }
}

fn help_command(zinc: &mut Zinc, ucid: ConnectionId, name: &str, cx: &Context<'_>) -> Effects<Msg> {
    let Some(OpenDialog::Help(caller)) = zinc.dialog(ucid) else {
        return Effects::none();
    };
    let mut caller = caller.clone();
    let connection = cx.world().connection(ucid);
    if connection.is_none() && !ucid.local() {
        return Effects::none();
    }
    caller.admin = ucid.local() || connection.is_some_and(|connection| connection.admin);
    caller.uname = connection.map_or_else(String::new, |connection| connection.uname.clone());
    let Some(usage) = Cmd::usage(name) else {
        return Effects::none();
    };
    if usage.admin() && !caller.admin {
        return caller.reply("^1This command is for admins only");
    }
    let Ok(cmd) = name.parse::<Cmd>() else {
        return Effects::none();
    };
    zinc.set_dialog(ucid, None)
        .and(command(zinc, caller, cmd, cx))
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "the router hands each handler its caller"
)]
fn command(zinc: &mut Zinc, caller: Caller, cmd: Cmd, cx: &Context<'_>) -> Effects<Msg> {
    match cmd {
        Cmd::Cars => zinc.toggle_cars(caller.ucid, cx),
        Cmd::Stats | Cmd::Rank => {
            if matches!(zinc.dialog(caller.ucid), Some(OpenDialog::Rank(_))) {
                return zinc.set_dialog(caller.ucid, None);
            }
            let effects = zinc.set_dialog(caller.ucid, Some(OpenDialog::Rank(RankView::Loading)));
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
            if matches!(zinc.dialog(caller.ucid), Some(OpenDialog::Top(_))) {
                return zinc.set_dialog(caller.ucid, None);
            }
            zinc.load_top_page(caller.ucid, 0)
        }
        Cmd::Motd if zinc.motd.is_some() => {
            zinc.set_dialog(caller.ucid, Some(OpenDialog::Welcome(0)))
        }
        Cmd::Motd => Effects::none(),
        Cmd::Uidebug => zinc.toggle_ui_preview(caller.ucid),
        Cmd::Help => zinc.toggle_help(caller),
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
        Cmd::Rotate { combo } => {
            if zinc.rotation.is_none() {
                return caller.reply("^1Combo rotation is not connected to a database");
            }
            tracing::info!(uname = %caller.uname, ?combo, "admin asked to rotate");
            zinc.start_rotation(combo, Some(caller.ucid), cx)
        }
    }
}

#[cfg(test)]
mod tests;
