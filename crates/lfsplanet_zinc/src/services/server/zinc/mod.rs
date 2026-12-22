//! ZINC's rules: points for clean, confirmed results, yellow flags and
//! collisions counted while racing, and per-combo vehicle/setup enforcement.
//!
//! Only currently connected players are kept in memory; driver records, `!rank`
//! and `!top` are loaded on demand from PostgreSQL via `Effects::keyed_task`.

mod cars;
pub(crate) mod driver;
mod events;
mod join;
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
    insim::{Npl, TinyType},
};
use insim_extra::{
    chat::ChatCommand,
    director::{DirectorCommand, DirectorPhase},
    kitcar::{
        Context, Effects,
        input::{Started, Stopping},
        services::router::{Caller, Router},
    },
    world::event::{Connected, Disconnected, WorldReady},
};
use rand::seq::IndexedRandom;

use self::{driver::Driver, race::Race};
use super::{
    motd::Motd,
    rotation::{DbRotation, ZincCombo, ZincComboMeta, track_site},
    store::Store,
    ui::{
        self,
        top::{PER_PAGE, TopPage, TopTarget, TopView},
    },
};
use crate::{safety::format_rating, services::record::DriverName};

#[derive(Debug, Clone, ChatCommand)]
pub(crate) enum Cmd {
    /// This venue's cars and setup requirements. Toggle with !cars or !track.
    #[chat(alias = "track")]
    Cars,
    /// The leaderboard from #1. Again to close.
    Top,
    /// The leaderboard jumped to your position. Again to close.
    Rank,
    /// Your points, safety rating and incidents. Again to close.
    Stats,
    /// Reopen the message of the day.
    Motd,
    /// Toggle a private preview of the in-game HUD and prompts.
    Uidebug,
    /// Open the clickable command guide. Again to close.
    Help,
    /// Advance to the next session stage (practice to race, or end the race).
    #[chat(admin)]
    Advance,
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

/// How long players have to vote for the next combo in the lobby.
pub(crate) const LOBBY_VOTE_DURATION: Duration = Duration::from_secs(30);

/// Number of combo options presented in a lobby vote.
const BALLOT_SIZE: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum LoadTask {
    Driver(ConnectionId),
    Top(ConnectionId),
    Rotate,
    RetryRotate,
    LobbyVoteEnd,
}

/// Active lobby vote between candidate combos.
#[derive(Debug, Clone)]
pub(crate) struct LobbyVote {
    pub(crate) options: Vec<ZincCombo>,
    pub(crate) votes: HashMap<ConnectionId, usize>,
    pub(crate) ends_at: Instant,
}

impl LobbyVote {
    pub(crate) fn vote_count(&self, index: usize) -> usize {
        self.votes
            .values()
            .filter(|&&choice| choice == index)
            .count()
    }

    pub(crate) fn vote_of(&self, ucid: ConnectionId) -> Option<usize> {
        self.votes.get(&ucid).copied()
    }

    fn all_voted(&self, world: &insim_extra::world::World) -> bool {
        world.connection_count() > 0
            && world
                .connections()
                .all(|conn| self.votes.contains_key(&conn.ucid))
    }

    fn pick_winner(mut self) -> (ZincCombo, usize) {
        let counts: Vec<usize> = (0..self.options.len())
            .map(|idx| self.vote_count(idx))
            .collect();
        let max_votes = counts.iter().copied().max().unwrap_or(0);
        let tied: Vec<usize> = counts
            .iter()
            .enumerate()
            .filter_map(|(idx, &count)| (count == max_votes).then_some(idx))
            .collect();
        let winner_idx = tied.choose(&mut rand::rng()).copied().unwrap_or(0);
        (self.options.swap_remove(winner_idx), max_votes)
    }
}

#[derive(Debug)]
enum DriverState {
    Loading,
    Loaded(Driver),
}

/// Live ZINC state: only currently connected players and the active race.
#[derive(Debug)]
pub(crate) struct Zinc {
    store: Store,
    rotation: Option<DbRotation>,
    /// The combo currently applied to the director.
    active_combo: Option<ZincCombo>,
    /// Active lobby vote between candidate combos, if any.
    lobby_vote: Option<LobbyVote>,
    /// Whether a rotation load is currently in flight.
    loading_combo: bool,
    drivers: HashMap<ConnectionId, DriverState>,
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
    Help,
    Welcome(usize),
    Cars(usize),
    Stats,
    Top(TopView),
}

impl OpenDialog {
    fn panel(&self) -> Panel {
        match self {
            Self::Help => Panel::Help,
            Self::Welcome(_) => Panel::Welcome,
            Self::Cars(_) => Panel::Cars,
            Self::Stats => Panel::Stats,
            Self::Top(_) => Panel::Top,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Panel {
    Help,
    Welcome,
    Cars,
    Stats,
    Top,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GarageStep {
    Prev,
    Next,
}

#[derive(Debug, Clone)]
pub(crate) enum Msg {
    HelpCommand(ConnectionId, Cmd),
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
    WelcomePage(ConnectionId, usize),
    TopNavigate(ConnectionId, TopTarget),
    CarsPage(ConnectionId, usize),
    TopLoaded {
        ucid: ConnectionId,
        result: Result<TopPage, String>,
    },
    PlayersLoaded(Result<Vec<Npl>, String>),
    RotateLoaded {
        ucid: Option<ConnectionId>,
        result: Result<Box<ZincCombo>, String>,
    },
    BallotLoaded(Result<Vec<ZincCombo>, String>),
    LobbyVote {
        ucid: ConnectionId,
        option: usize,
    },
    LobbyVoteEnded,
    RetryRotate,
}

pub(super) fn spec_packet(
    world: &insim_extra::world::World,
    ucid: ConnectionId,
    ptype: insim::insim::PlayerType,
    pname: &str,
) -> Option<insim::insim::Mst> {
    if ptype.contains(insim::insim::PlayerType::AI) {
        Some(insim::insim::Mst::new(format!("/spec {pname}")))
    } else {
        world
            .connection(ucid)
            .map(insim_extra::world::ConnectionInfo::spec)
    }
}

fn map_err_string<T>(result: anyhow::Result<T>) -> Result<T, String> {
    result.map_err(|error| format!("{error:#}"))
}

impl Zinc {
    #[cfg(test)]
    pub(crate) fn round_vote(
        &self,
        world: &insim_extra::world::World,
        ucid: ConnectionId,
    ) -> Option<(time::OffsetDateTime, Option<bool>)> {
        self.race.as_ref()?.vote_view(world, ucid)
    }

    fn toggle_cars(&mut self, ucid: ConnectionId) -> Effects<Msg> {
        if matches!(self.dialog(ucid), Some(OpenDialog::Cars(_))) {
            return self.set_dialog(ucid, None);
        }
        self.set_dialog(ucid, Some(OpenDialog::Cars(0)))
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
            let _ = self.drivers.insert(ucid, DriverState::Loaded(driver));
            return Self::welcome(ucid, uname, driver, existing);
        }
        let _ = self.drivers.entry(ucid).or_insert(DriverState::Loading);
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

    fn welcome(ucid: ConnectionId, uname: &str, driver: Driver, existing: bool) -> Effects<Msg> {
        tracing::info!(
            uname,
            points = driver.points,
            safety_rating = driver.safety_rating,
            "driver connected"
        );
        if existing {
            return Effects::none();
        }
        Effects::new().message(
            format!(
                "^7ZINC: ^2{} point(s)^7, SR ^6{}^7 - type ^3!help^7 or ^3!cars",
                driver.points,
                format_rating(driver.safety_rating),
            ),
            ucid,
        )
    }

    pub(crate) fn new() -> Self {
        Self {
            store: Store::default(),
            rotation: None,
            active_combo: None,
            lobby_vote: None,
            loading_combo: false,
            drivers: HashMap::new(),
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

    pub(super) fn loaded_driver(&self, ucid: ConnectionId) -> Option<Driver> {
        match self.drivers.get(&ucid) {
            Some(DriverState::Loaded(driver)) => Some(*driver),
            _ => None,
        }
    }

    pub(super) fn driver_mut(&mut self, ucid: ConnectionId) -> &mut Driver {
        let slot = self
            .drivers
            .entry(ucid)
            .or_insert(DriverState::Loaded(Driver::default()));
        if !matches!(slot, DriverState::Loaded(_)) {
            *slot = DriverState::Loaded(Driver::default());
        }
        let DriverState::Loaded(driver) = slot else {
            unreachable!()
        };
        driver
    }

    /// A connected driver's record, or a fresh one if not yet loaded.
    pub(crate) fn driver(&self, ucid: ConnectionId) -> Driver {
        self.loaded_driver(ucid).unwrap_or_default()
    }

    pub(crate) fn ui_epoch(&self) -> Option<Instant> {
        self.ui_epoch
    }

    fn toggle_help(&mut self, ucid: ConnectionId) -> Effects<Msg> {
        let dialog = if matches!(self.dialog(ucid), Some(OpenDialog::Help)) {
            None
        } else {
            Some(OpenDialog::Help)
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

    pub(crate) fn lobby_vote(&self) -> Option<&LobbyVote> {
        self.lobby_vote.as_ref()
    }

    #[cfg(test)]
    pub(crate) fn set_loading_combo(&mut self, loading: bool) {
        self.loading_combo = loading;
    }

    fn apply_combo(&mut self, combo: ZincCombo, ucid: Option<ConnectionId>) -> Effects<Msg> {
        let config = combo.config.clone();
        let effects = ucid.map_or_else(Effects::none, |ucid| {
            Effects::new().message(format!("^3Moving on to {}", combo.meta.combo_id), ucid)
        });
        self.active_combo = Some(combo);
        effects.director(DirectorCommand::apply(config))
    }

    fn schedule_rotate_retry(cx: &Context<'_>) -> Effects<Msg> {
        Effects::new().schedule(
            LoadTask::RetryRotate,
            cx.now() + ROTATION_RETRY_DELAY,
            Msg::RetryRotate,
        )
    }

    fn rotate_loaded(
        &mut self,
        ucid: Option<ConnectionId>,
        result: Result<Box<ZincCombo>, String>,
        cx: &Context<'_>,
    ) -> Effects<Msg> {
        self.loading_combo = false;
        match result {
            Ok(combo) => self.apply_combo(*combo, ucid),
            Err(error) => {
                tracing::warn!(?ucid, %error, "failed to load combo");
                match ucid {
                    Some(ucid) => Effects::new().message(format!("^1{error}"), ucid),
                    None => Self::schedule_rotate_retry(cx),
                }
            }
        }
    }

    pub(super) fn ensure_initial_rotation(&mut self, cx: &Context<'_>) -> Effects<Msg> {
        if self.active_combo.is_some() || self.loading_combo || self.lobby_vote.is_some() {
            return Effects::none();
        }
        self.start_initial_rotation(cx)
    }

    fn start_initial_rotation(&mut self, cx: &Context<'_>) -> Effects<Msg> {
        if self.rotation.is_none() {
            return Effects::none();
        }
        if cx.world().lobby_track().is_some() {
            self.start_lobby_vote(cx)
        } else {
            // End any pre-existing session so LFS returns to the lobby, where
            // `lobby_entered` opens the vote (or rotates directly if empty).
            Effects::new().packet(insim_extra::commands::end())
        }
    }

    pub(super) fn start_lobby_vote(&mut self, cx: &Context<'_>) -> Effects<Msg> {
        if cx.world().connection_count() == 0 {
            return self.start_rotation(None, None, cx);
        }
        let current_class = self
            .active_combo
            .as_ref()
            .and_then(|active| active.meta.primary_class().map(str::to_owned));
        self.spawn_rotation(cx, |rotation, combo_id, site, players| async move {
            Msg::BallotLoaded(map_err_string(
                rotation
                    .next_ballot(combo_id, site, current_class, players, BALLOT_SIZE)
                    .await,
            ))
        })
    }

    fn ballot_loaded(
        &mut self,
        result: Result<Vec<ZincCombo>, String>,
        cx: &Context<'_>,
    ) -> Effects<Msg> {
        self.loading_combo = false;
        match result {
            Ok(mut options) if !options.is_empty() => {
                if options.len() == 1
                    || cx.world().connection_count() == 0
                    || cx.world().lobby_track().is_none()
                {
                    return self.apply_combo(options.remove(0), None);
                }
                let ends_at = cx.now() + LOBBY_VOTE_DURATION;
                self.lobby_vote = Some(LobbyVote {
                    options,
                    votes: HashMap::new(),
                    ends_at,
                });
                Effects::new().schedule(LoadTask::LobbyVoteEnd, ends_at, Msg::LobbyVoteEnded)
            }
            Ok(_) => Self::schedule_rotate_retry(cx),
            Err(error) => {
                tracing::warn!(%error, "failed to load combo ballot");
                Self::schedule_rotate_retry(cx)
            }
        }
    }

    fn cast_lobby_vote(
        &mut self,
        ucid: ConnectionId,
        option: usize,
        cx: &Context<'_>,
    ) -> Effects<Msg> {
        if cx.world().connection(ucid).is_none() {
            return Effects::none();
        }
        let Some(vote) = &mut self.lobby_vote else {
            return Effects::none();
        };
        if option >= vote.options.len() {
            return Effects::none();
        }
        let _ = vote.votes.insert(ucid, option);
        if vote.all_voted(cx.world()) {
            self.finish_lobby_vote()
        } else {
            Effects::none()
        }
    }

    fn finish_lobby_vote(&mut self) -> Effects<Msg> {
        let Some(vote) = self.lobby_vote.take() else {
            return Effects::none();
        };
        let (winner, votes) = vote.pick_winner();
        let label = winner.display_name().to_owned();
        let message = if votes == 0 {
            format!("^3Next up: ^7{label}")
        } else {
            let plural = if votes == 1 { "" } else { "s" };
            format!("^3Vote complete: ^7{label} ^8({votes} vote{plural})")
        };
        Effects::new()
            .cancel(LoadTask::LobbyVoteEnd)
            .message(message, ConnectionId::ALL)
            .and(self.apply_combo(winner, None))
    }

    fn start_rotation(
        &mut self,
        combo: Option<String>,
        ucid: Option<ConnectionId>,
        cx: &Context<'_>,
    ) -> Effects<Msg> {
        self.spawn_rotation(cx, |rotation, combo_id, site, players| async move {
            let result = map_err_string(
                match combo {
                    Some(id) => rotation.load_combo(&id).await,
                    None => rotation.next_combo(combo_id, site, players).await,
                }
                .map(Box::new),
            );
            Msg::RotateLoaded { ucid, result }
        })
    }

    fn spawn_rotation<F, Fut>(&mut self, cx: &Context<'_>, load: F) -> Effects<Msg>
    where
        F: FnOnce(DbRotation, Option<String>, Option<String>, i32) -> Fut,
        Fut: std::future::Future<Output = Msg> + Send + 'static,
    {
        let Some(rotation) = self.rotation.clone() else {
            return Effects::none();
        };
        self.loading_combo = true;
        self.lobby_vote = None;
        let current_combo_id = self
            .active_combo
            .as_ref()
            .map(|active| active.meta.combo_id.clone());
        let current_site = self
            .active_combo
            .as_ref()
            .map(|active| track_site(active.config.track).to_owned())
            .or_else(|| cx.world().track().map(|track| track_site(track).to_owned()));
        let player_count = i32::try_from(cx.world().connection_count()).unwrap_or(i32::MAX);
        let fut = load(rotation, current_combo_id, current_site, player_count);
        Effects::new()
            .cancel(LoadTask::RetryRotate)
            .cancel(LoadTask::LobbyVoteEnd)
            .keyed_task(LoadTask::Rotate, move |_| fut)
    }

    fn clear_connection(&mut self, ucid: ConnectionId) {
        let _ = self.ui_previews.remove(&ucid);
        let _ = self.drivers.remove(&ucid);
        let _ = self.garage_ui.remove(&ucid);
    }

    fn set_dialog(&mut self, ucid: ConnectionId, dialog: Option<OpenDialog>) -> Effects<Msg> {
        let previous = match dialog {
            Some(dialog) => self.dialogs.insert(ucid, dialog),
            None => self.dialogs.remove(&ucid),
        };
        match previous {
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
        let _ = self.drivers.remove(&ucid);
        let still_same = cx
            .world()
            .connection(ucid)
            .is_some_and(|conn| conn.uname.eq_ignore_ascii_case(uname));
        if !still_same {
            return Effects::none();
        }
        match result {
            Ok(driver) => {
                let _ = self.drivers.insert(ucid, DriverState::Loaded(driver));
                Self::welcome(ucid, uname, driver, existing)
            }
            Err(error) => {
                tracing::error!(%uname, %error, "failed to load driver");
                Effects::none()
            }
        }
    }

    fn load_top(&mut self, ucid: ConnectionId, uname: String, target: TopTarget) -> Effects<Msg> {
        let effects = self.set_dialog(ucid, Some(OpenDialog::Top(TopView::Loading { target })));
        let store = self.store.clone();
        effects.keyed_task(LoadTask::Top(ucid), move |_| async move {
            let result = map_err_string(store.load_top(&uname, target, PER_PAGE).await);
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
        .on(events::lobby_entered)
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
        if conn.uname.is_empty() || zinc.drivers.contains_key(&conn.ucid) {
            continue;
        }
        effects =
            effects.and(zinc.load_connecting_driver(conn.ucid, &conn.uname, &conn.pname, true));
    }
    if cx.world().track().is_some() {
        effects = effects.and(zinc.ensure_initial_rotation(cx));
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
    zinc.ensure_initial_rotation(cx)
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

fn left(zinc: &mut Zinc, event: &Disconnected, cx: &Context<'_>) -> Effects<Msg> {
    let ucid = event.ucid;
    zinc.clear_connection(ucid);
    let mut effects = zinc.set_dialog(ucid, None).cancel(LoadTask::Driver(ucid));
    if let Some(vote) = &mut zinc.lobby_vote {
        let _ = vote.votes.remove(&ucid);
        if cx.world().connection_count() == 0 || vote.all_voted(cx.world()) {
            effects = effects.and(zinc.finish_lobby_vote());
        }
    }
    effects
}

fn message(zinc: &mut Zinc, msg: Msg, cx: &Context<'_>) -> Effects<Msg> {
    match msg {
        Msg::HelpCommand(ucid, cmd) => help_command(zinc, ucid, cmd, cx),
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
        Msg::CarsPage(ucid, page) => {
            if let Some(OpenDialog::Cars(slot)) = zinc.dialogs.get_mut(&ucid) {
                *slot = page;
            }
            Effects::none()
        }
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
        Msg::TopNavigate(ucid, target) => {
            if matches!(zinc.dialog(ucid), Some(OpenDialog::Top(_))) {
                let uname = cx
                    .world()
                    .connection(ucid)
                    .map_or_default(|connection| connection.uname.clone());
                zinc.load_top(ucid, uname, target)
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
        Msg::BallotLoaded(result) => zinc.ballot_loaded(result, cx),
        Msg::LobbyVote { ucid, option } => zinc.cast_lobby_vote(ucid, option, cx),
        Msg::LobbyVoteEnded => zinc.finish_lobby_vote(),
        Msg::RetryRotate if zinc.loading_combo || zinc.lobby_vote.is_some() => Effects::none(),
        Msg::RetryRotate => zinc.start_initial_rotation(cx),
    }
}

fn help_command(zinc: &mut Zinc, ucid: ConnectionId, cmd: Cmd, cx: &Context<'_>) -> Effects<Msg> {
    if !matches!(zinc.dialog(ucid), Some(OpenDialog::Help)) {
        return Effects::none();
    }
    let connection = cx.world().connection(ucid);
    if connection.is_none() && !ucid.local() {
        return Effects::none();
    }
    let admin = ucid.local() || connection.is_some_and(|connection| connection.admin);
    if matches!(cmd, Cmd::Advance | Cmd::Rotate { .. } | Cmd::Xp { .. }) && !admin {
        return Effects::new().message("^1This command is for admins only", ucid);
    }
    let uname = connection.map_or_else(String::new, |connection| connection.uname.clone());
    zinc.set_dialog(ucid, None)
        .and(run_command(zinc, ucid, uname, cmd, cx))
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "the router hands each handler its caller"
)]
fn command(zinc: &mut Zinc, caller: Caller, cmd: Cmd, cx: &Context<'_>) -> Effects<Msg> {
    run_command(zinc, caller.ucid, caller.uname, cmd, cx)
}

fn run_command(
    zinc: &mut Zinc,
    ucid: ConnectionId,
    uname: String,
    cmd: Cmd,
    cx: &Context<'_>,
) -> Effects<Msg> {
    match cmd {
        Cmd::Cars => zinc.toggle_cars(ucid),
        Cmd::Stats => {
            if matches!(zinc.dialog(ucid), Some(OpenDialog::Stats)) {
                return zinc.set_dialog(ucid, None);
            }
            zinc.set_dialog(ucid, Some(OpenDialog::Stats))
        }
        Cmd::Rank => {
            if matches!(zinc.dialog(ucid), Some(OpenDialog::Top(_))) {
                return zinc.set_dialog(ucid, None);
            }
            zinc.load_top(ucid, uname, TopTarget::Me)
        }
        Cmd::Top => {
            if matches!(zinc.dialog(ucid), Some(OpenDialog::Top(_))) {
                return zinc.set_dialog(ucid, None);
            }
            zinc.load_top(ucid, uname, TopTarget::Page(0))
        }
        Cmd::Motd if zinc.motd.is_some() => zinc.set_dialog(ucid, Some(OpenDialog::Welcome(0))),
        Cmd::Motd => Effects::none(),
        Cmd::Uidebug => zinc.toggle_ui_preview(ucid),
        Cmd::Help => zinc.toggle_help(ucid),
        Cmd::Xp { action, rate } => {
            if action
                .as_deref()
                .is_some_and(|action| !action.eq_ignore_ascii_case("rate"))
            {
                return Effects::new()
                    .message("^1Use !xp rate <1-255> (1 = normal, 2 = double)", ucid);
            }
            let Some(rate) = rate else {
                let current = zinc.race.as_ref().map_or_else(String::new, |race| {
                    format!("; current race: {}x", race.xp_rate)
                });
                return Effects::new()
                    .message(format!("^3XP rate: {}x{current}", zinc.xp_rate), ucid);
            };
            zinc.xp_rate = rate.get();
            tracing::info!(%uname, rate = rate.get(), "admin set XP rate");
            Effects::new().message(
                format!("^3XP rate set to {rate}x for races starting from now"),
                ConnectionId::ALL,
            )
        }
        Cmd::Advance => {
            tracing::info!(%uname, "admin asked to advance stage");
            Effects::new().director(DirectorCommand::Advance)
        }
        Cmd::Rotate { combo } => {
            if zinc.rotation.is_none() {
                return Effects::new()
                    .message("^1Combo rotation is not connected to a database", ucid);
            }
            tracing::info!(%uname, ?combo, "admin asked to rotate");
            zinc.start_rotation(combo, Some(ucid), cx)
        }
    }
}

#[cfg(test)]
mod tests;
