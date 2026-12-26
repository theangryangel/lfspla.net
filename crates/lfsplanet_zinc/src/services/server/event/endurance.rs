//! Drop-in endurance special event Kitcar service.
//!
//! Runs the event's combo in LFS Practice mode (`RaceLaps::Practice`) so
//! players can come and go freely without conflicting LFS race scoreboards or
//! empty-server race-end issues. Every completed human `Packet::Lap` before
//! `ends_at` is appended to `zinc_event_lap` in PostgreSQL. When `ends_at`
//! arrives, laps stop counting, the event is marked finished, the podium is
//! announced, and the server stays in a quiet post-event state until an admin
//! runs `!event end`.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use insim::{
    identifiers::{ConnectionId, PlayerId},
    insim::{
        BtnStyle, Cim, Con, Flg, FlgType, JrrAction, Lap, Npl, Obh, Pen, PenaltyInfo, Pit,
        PlayerType, Slc, Tiny, TinyType, Vtn, VtnAction,
    },
};
use insim_extra::{
    chat::ChatCommand,
    director::DirectorCommand,
    kitcar::{
        Context, Effects,
        input::{Started, Stopping},
        services::router::{Caller, Router},
    },
    ui::{self, Node, Ui},
    world::event::{Disconnected, LobbyEntered, PlayerLeft, WorldReady},
};
use lfsplanet_core::{milliseconds::Milliseconds, models::player::Model as Player};
use sea_orm::DatabaseConnection;
use time::OffsetDateTime;

use super::finish_event;
use crate::{
    models::{
        event as zinc_event,
        event_incident::{self, NewEventIncident},
        event_lap,
        incident::IncidentKind,
        stats::{EventStanding, event_standings},
    },
    safety::CONTACT_MERGE_WINDOW,
    services::{
        record::{DriverName, display_name},
        server::{
            guard::{VehicleGuard, jrr_reply},
            rotation::ZincCombo,
            ui::{
                BUTTON_HEIGHT, cars,
                dialog::{Align, Dialog, paginate, table_header, table_row_styled},
                top::PER_PAGE as TOP_PER_PAGE,
                topbar::{
                    GARAGE_RIGHT_INSET, GarageStep, GarageUi, RIGHT_INSET, WIDTH, garage_bar_view,
                },
            },
        },
    },
};

/// LFS reports `3_600_000` ms (`60:00.000`) on `IS_LAP` for untimed out-laps
/// and invalid crossings in Practice mode.
const INVALID_LAP_MS: i64 = 3_600_000;

const TOP_DIALOG_WIDTH: u16 = 116;
const TOP_COLS: [u16; 5] = [10, 42, 14, 24, 24];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum TimerKey {
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Running,
    Finalizing,
    Finished,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpenDialog {
    Help,
    Cars(usize),
    Top(usize),
}

#[derive(Debug, Clone, Copy, ChatCommand)]
pub(crate) enum Cmd {
    /// Show available event commands.
    Help,
    /// Show the current endurance leaderboard.
    Top,
    /// Show the leaderboard at your position.
    Rank,
    /// Show this event's venue and allowed cars.
    #[chat(alias = "track")]
    Cars,
}

#[derive(Debug, Clone)]
pub(crate) enum Msg {
    StandingsUpdated(&'static str, Result<Vec<EventStanding>, String>),
    IncidentRecorded(Result<(), String>),
    TimeExpired,
    Finished(Result<Vec<EventStanding>, String>),
    CloseDialog(ConnectionId),
    CarsPage(ConnectionId, usize),
    TopPage(ConnectionId, usize),
    TopMe(ConnectionId),
    HelpCommand(ConnectionId, Cmd),
    GarageVariant(ConnectionId, GarageStep),
}

pub(crate) struct Endurance {
    event: zinc_event::Model,
    combo: ZincCombo,
    database: DatabaseConnection,
    phase: Phase,
    ends_at_instant: Option<Instant>,
    director_applied: bool,
    guard: VehicleGuard,
    recent_contacts: HashMap<(PlayerId, PlayerId), Instant>,
    standings: Vec<EventStanding>,
    dialogs: HashMap<ConnectionId, OpenDialog>,
    garage_ui: GarageUi,
}

impl Endurance {
    pub(crate) fn new(
        event: zinc_event::Model,
        combo: ZincCombo,
        database: DatabaseConnection,
    ) -> Self {
        let phase = if event.finished_at.is_some() {
            Phase::Finished
        } else {
            Phase::Running
        };
        Self {
            event,
            combo,
            database,
            phase,
            ends_at_instant: None,
            director_applied: false,
            guard: VehicleGuard::default(),
            recent_contacts: HashMap::new(),
            standings: Vec::new(),
            dialogs: HashMap::new(),
            garage_ui: GarageUi::default(),
        }
    }

    fn ends_at(&self) -> Option<OffsetDateTime> {
        self.event.ends_at
    }

    fn is_accepting_laps(&self, now: OffsetDateTime) -> bool {
        self.phase == Phase::Running && self.ends_at().is_none_or(|ends_at| now < ends_at)
    }

    fn apply_director_if_needed(&mut self, cx: &Context<'_>) -> Effects<Msg> {
        if self.director_applied || cx.world().track().is_none() {
            return Effects::none();
        }
        if cx.world().lobby_track().is_none() {
            // End any running session first; `lobby_entered` will apply the
            // event's Practice config once LFS returns to the lobby.
            return Effects::new().packet(insim_extra::commands::end());
        }
        self.director_applied = true;
        Effects::new().director(DirectorCommand::Apply(Box::new(self.combo.config.clone())))
    }

    fn schedule_timers(&mut self, now_instant: Instant) -> Effects<Msg> {
        if self.phase != Phase::Running {
            return Effects::none();
        }
        let Some(ends_at) = self.ends_at() else {
            return Effects::none();
        };
        let now = OffsetDateTime::now_utc();
        if now >= ends_at {
            return self.start_finalization();
        }
        let remaining = (ends_at - now)
            .try_into()
            .unwrap_or_else(|_| Duration::from_secs(1));
        self.ends_at_instant = Some(now_instant + remaining);
        Effects::new().schedule_after(TimerKey::End, remaining, Msg::TimeExpired)
    }

    fn start_finalization(&mut self) -> Effects<Msg> {
        if self.phase != Phase::Running {
            return Effects::none();
        }
        self.phase = Phase::Finalizing;
        self.ends_at_instant = None;
        let database = self.database.clone();
        let event_id = self.event.id.clone();
        Effects::new()
            .cancel(TimerKey::End)
            .task(move |_| async move {
                Msg::Finished(
                    finish_event(&database, &event_id, OffsetDateTime::now_utc())
                        .await
                        .map_err(|err| format!("{err:#}")),
                )
            })
    }

    fn load_standings(&self) -> Effects<Msg> {
        let database = self.database.clone();
        let event_id = self.event.id.clone();
        Effects::new().task(move |_| async move {
            Msg::StandingsUpdated(
                "load event standings",
                event_standings(&database, &event_id)
                    .await
                    .map_err(|err| format!("{err:#}")),
            )
        })
    }
}

pub(crate) fn router(endurance: Endurance) -> Router<Endurance, Msg> {
    Router::<_, Msg>::with_messages(endurance)
        .on(started)
        .on(world_ready)
        .on(lobby_entered)
        .on(stopping)
        .on(interface_mode_changed)
        .on(car_selected)
        .on(join_request)
        .on(pit_stop)
        .on(player_left)
        .on(connection_left)
        .on(lap_completed)
        .on(flagged)
        .on(collided)
        .on(object_hit)
        .on(penalised)
        .on(vote_notify)
        .on_msg(message)
        .commands(command)
        .view(view)
}

#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "Router::on passes inputs by reference"
)]
fn started(state: &mut Endurance, _: &Started, cx: &Context<'_>) -> Effects<Msg> {
    let effects = state
        .load_standings()
        .and(state.schedule_timers(cx.now()))
        .and(state.apply_director_if_needed(cx));
    let status = match state.phase {
        Phase::Running => format!(
            "^3{} ^7is live! Come and go as you please - most laps wins. Type ^3!top ^7for standings.",
            state.event.name
        ),
        Phase::Finalizing | Phase::Finished => format!(
            "^2{} ^7has finished. Type ^3!top ^7for final standings.",
            state.event.name
        ),
    };
    effects.message(status, ConnectionId::ALL)
}

#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "Router::on passes inputs by reference"
)]
fn world_ready(state: &mut Endurance, _: &WorldReady, cx: &Context<'_>) -> Effects<Msg> {
    state.apply_director_if_needed(cx)
}

#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "Router::on passes inputs by reference"
)]
fn lobby_entered(state: &mut Endurance, _: &LobbyEntered, cx: &Context<'_>) -> Effects<Msg> {
    state.apply_director_if_needed(cx)
}

#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "Router::on passes inputs by reference"
)]
fn stopping(_: &mut Endurance, _: &Stopping, _: &Context<'_>) -> Effects<Msg> {
    // Do NOT finalize on Stopping: a mid-event restart / SIGTERM must leave the
    // event active so it resumes cleanly on reboot.
    Effects::none()
}

fn vote_notify(_: &mut Endurance, vtn: &Vtn, _: &Context<'_>) -> Effects<Msg> {
    if vtn.action == VtnAction::None || vtn.ucid.local() {
        return Effects::none();
    }
    Effects::new()
        .packet(Tiny {
            subt: TinyType::Vtc,
            ..Tiny::default()
        })
        .message(
            "^3Sorry, voting is disabled during endurance events",
            vtn.ucid,
        )
}

fn join_request(state: &mut Endurance, npl: &Npl, cx: &Context<'_>) -> Effects<Msg> {
    if npl.nump != 0 {
        return state.guard.observe_setup(npl, Some(&state.combo.meta), cx);
    }
    if npl.ptype.contains(PlayerType::AI) {
        return Effects::new().packet(jrr_reply(npl.ucid, JrrAction::Reject));
    }
    VehicleGuard::check_join(npl, &state.combo.meta, cx)
}

fn pit_stop(state: &mut Endurance, pit: &Pit, cx: &Context<'_>) -> Effects<Msg> {
    state.guard.on_pit(pit, Some(&state.combo.meta), cx)
}

fn player_left(state: &mut Endurance, event: &PlayerLeft, _: &Context<'_>) -> Effects<Msg> {
    let plid = event.0.plid;
    state.guard.on_player_left(plid);
    state
        .recent_contacts
        .retain(|&(a, b), _| a != plid && b != plid);
    Effects::none()
}

fn interface_mode_changed(state: &mut Endurance, cim: &Cim, _: &Context<'_>) -> Effects<Msg> {
    state.garage_ui.on_cim(cim);
    Effects::none()
}

fn car_selected(state: &mut Endurance, slc: &Slc, _: &Context<'_>) -> Effects<Msg> {
    state.garage_ui.on_slc(slc);
    Effects::none()
}

fn connection_left(state: &mut Endurance, event: &Disconnected, _: &Context<'_>) -> Effects<Msg> {
    let _ = state.dialogs.remove(&event.ucid);
    state.garage_ui.remove(event.ucid);
    Effects::none()
}

fn lap_completed(state: &mut Endurance, lap: &Lap, cx: &Context<'_>) -> Effects<Msg> {
    let now = OffsetDateTime::now_utc();
    if !state.is_accepting_laps(now) {
        return Effects::none();
    }
    let lap_time_ms = i64::try_from(lap.ltime.as_millis()).unwrap_or(0);
    if lap_time_ms <= 0 || lap_time_ms >= INVALID_LAP_MS {
        return Effects::none();
    }
    let Some(driver) = human_driver(cx, lap.plid) else {
        return Effects::none();
    };
    let Some(vehicle) = cx.world().player(lap.plid).map(|player| player.vehicle) else {
        return Effects::none();
    };

    let handicap = state.guard.handicap(lap.plid);
    let Some(zinc_vehicle_id) = state
        .combo
        .meta
        .resolve_entry(vehicle, handicap)
        .map(|entry| entry.zinc_vehicle_id)
        .filter(|&id| id > 0)
    else {
        return Effects::none();
    };
    let event_id = state.event.id.clone();
    let database = state.database.clone();

    Effects::new().task(move |_| async move {
        let result: anyhow::Result<Vec<EventStanding>> = async {
            let player_row =
                Player::record_seen(&database, &driver.uname, &display_name(&driver)).await?;
            let _ = event_lap::Model::record(
                &database,
                &event_id,
                player_row.id,
                zinc_vehicle_id,
                lap_time_ms,
                now,
            )
            .await?;
            Ok(event_standings(&database, &event_id).await?)
        }
        .await;
        Msg::StandingsUpdated("record event lap", result.map_err(|err| format!("{err:#}")))
    })
}

fn human_driver(cx: &Context<'_>, plid: PlayerId) -> Option<DriverName> {
    let world = cx.world();
    let player = world
        .player(plid)
        .filter(|player| !player.ptype.contains(PlayerType::AI))?;
    let conn = world
        .connection(player.ucid)
        .filter(|conn| !conn.uname.is_empty())?;
    Some(DriverName {
        uname: conn.uname.clone(),
        pname: conn.pname.clone(),
    })
}

fn record_event_incident(
    state: &Endurance,
    cx: &Context<'_>,
    plid: PlayerId,
    other_plid: Option<PlayerId>,
    kind: IncidentKind,
    closing_speed: Option<f32>,
    detail: Option<serde_json::Value>,
) -> Effects<Msg> {
    let now = OffsetDateTime::now_utc();
    if !state.is_accepting_laps(now) {
        return Effects::none();
    }
    let Some(driver) = human_driver(cx, plid) else {
        return Effects::none();
    };
    let other_driver = other_plid.and_then(|pid| human_driver(cx, pid));
    let event_id = state.event.id.clone();
    let database = state.database.clone();

    Effects::new().task(move |_| async move {
        let result: anyhow::Result<()> = async {
            let player_row =
                Player::record_seen(&database, &driver.uname, &display_name(&driver)).await?;
            let other_player_id = match other_driver {
                Some(other) => {
                    let row =
                        Player::record_seen(&database, &other.uname, &display_name(&other)).await?;
                    Some(row.id)
                }
                None => None,
            };
            let _ = event_incident::Model::record(
                &database,
                NewEventIncident {
                    event_id,
                    player_id: player_row.id,
                    other_player_id,
                    kind,
                    occurred_at: now,
                    closing_speed,
                    detail,
                },
            )
            .await?;
            Ok(())
        }
        .await;
        Msg::IncidentRecorded(result.map_err(|err| format!("{err:#}")))
    })
}

fn flagged(state: &mut Endurance, flg: &Flg, cx: &Context<'_>) -> Effects<Msg> {
    if matches!((flg.flag, flg.offon), (FlgType::Yellow, true)) {
        record_event_incident(
            state,
            cx,
            flg.plid,
            None,
            IncidentKind::YellowFlag,
            None,
            None,
        )
    } else {
        Effects::none()
    }
}

fn collided(state: &mut Endurance, con: &Con, cx: &Context<'_>) -> Effects<Msg> {
    let speed = con.spclose.to_metres_per_sec();
    let now = cx.now();
    let mut effects = Effects::none();
    for (plid, other) in [(con.a.plid, con.b.plid), (con.b.plid, con.a.plid)] {
        if let Some(prev) = state.recent_contacts.get_mut(&(plid, other))
            && now.saturating_duration_since(*prev) <= CONTACT_MERGE_WINDOW
        {
            *prev = now;
            continue;
        }
        let _ = state.recent_contacts.insert((plid, other), now);
        effects = effects.and(record_event_incident(
            state,
            cx,
            plid,
            Some(other),
            IncidentKind::Collision,
            Some(speed),
            None,
        ));
    }
    effects
}

fn object_hit(state: &mut Endurance, obh: &Obh, cx: &Context<'_>) -> Effects<Msg> {
    record_event_incident(
        state,
        cx,
        obh.plid,
        None,
        IncidentKind::ObjectHit,
        Some(obh.spclose.to_metres_per_sec()),
        Some(serde_json::json!({
            "index": obh.index,
            "layout_object": obh.flags.is_layout_object(),
        })),
    )
}

fn penalised(state: &mut Endurance, pen: &Pen, cx: &Context<'_>) -> Effects<Msg> {
    if pen.oldpen != pen.newpen
        && matches!(
            pen.newpen,
            PenaltyInfo::Dt | PenaltyInfo::Sg | PenaltyInfo::Seconds30 | PenaltyInfo::Seconds45
        )
    {
        record_event_incident(
            state,
            cx,
            pen.plid,
            None,
            IncidentKind::Penalty,
            None,
            Some(serde_json::json!({
                "penalty": pen.newpen,
                "reason": pen.reason,
            })),
        )
    } else {
        Effects::none()
    }
}

fn message(state: &mut Endurance, msg: Msg, cx: &Context<'_>) -> Effects<Msg> {
    match msg {
        Msg::StandingsUpdated(_, Ok(standings)) => {
            state.standings = standings;
            Effects::none()
        }
        Msg::StandingsUpdated(action, Err(error)) => {
            tracing::error!(event = %state.event.id, %error, "failed to {action}");
            Effects::none()
        }
        Msg::IncidentRecorded(Ok(())) => Effects::none(),
        Msg::IncidentRecorded(Err(error)) => {
            tracing::error!(event = %state.event.id, %error, "failed to record event incident");
            Effects::none()
        }
        Msg::TimeExpired => state.start_finalization(),
        Msg::Finished(Ok(standings)) => {
            state.phase = Phase::Finished;
            state.event.finished_at = Some(OffsetDateTime::now_utc());
            state.standings = standings;
            if state.standings.is_empty() {
                return Effects::new().message(
                    format!(
                        "^2{} ^7has finished! No laps were recorded.",
                        state.event.name
                    ),
                    ConnectionId::ALL,
                );
            }
            announce_finish(&state.event.name, &state.standings)
        }
        Msg::Finished(Err(error)) => {
            tracing::error!(event = %state.event.id, %error, "failed to finish endurance event");
            state.phase = Phase::Finished;
            Effects::new().message(
                format!(
                    "^1{} ^7ended, but marking finished failed - check server logs.",
                    state.event.name
                ),
                ConnectionId::ALL,
            )
        }
        Msg::CloseDialog(ucid) => {
            let _ = state.dialogs.remove(&ucid);
            Effects::none()
        }
        Msg::CarsPage(ucid, page) => {
            if let Some(OpenDialog::Cars(slot)) = state.dialogs.get_mut(&ucid) {
                *slot = page;
            }
            Effects::none()
        }
        Msg::TopPage(ucid, page) => {
            if let Some(OpenDialog::Top(slot)) = state.dialogs.get_mut(&ucid) {
                *slot = page;
            }
            Effects::none()
        }
        Msg::TopMe(ucid) => {
            if let Some(page) = me_page(state, ucid, cx)
                && let Some(OpenDialog::Top(slot)) = state.dialogs.get_mut(&ucid)
            {
                *slot = page;
            }
            Effects::none()
        }
        Msg::HelpCommand(ucid, cmd) => {
            if !matches!(state.dialogs.get(&ucid), Some(OpenDialog::Help)) {
                return Effects::none();
            }
            let _ = state.dialogs.remove(&ucid);
            dispatch_command(state, ucid, cmd, cx)
        }
        Msg::GarageVariant(ucid, step) => {
            state.garage_ui.step(ucid, step, &state.combo.meta, cx);
            Effects::none()
        }
    }
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "Router::commands passes Caller by value"
)]
fn command(state: &mut Endurance, caller: Caller, cmd: Cmd, cx: &Context<'_>) -> Effects<Msg> {
    dispatch_command(state, caller.ucid, cmd, cx)
}

fn dispatch_command(
    state: &mut Endurance,
    ucid: ConnectionId,
    cmd: Cmd,
    cx: &Context<'_>,
) -> Effects<Msg> {
    let next = match cmd {
        Cmd::Help => OpenDialog::Help,
        Cmd::Cars => OpenDialog::Cars(0),
        Cmd::Top => OpenDialog::Top(0),
        Cmd::Rank => OpenDialog::Top(me_page(state, ucid, cx).unwrap_or(0)),
    };
    if state
        .dialogs
        .get(&ucid)
        .is_some_and(|open| std::mem::discriminant(open) == std::mem::discriminant(&next))
    {
        let _ = state.dialogs.remove(&ucid);
    } else {
        let _ = state.dialogs.insert(ucid, next);
    }
    Effects::none()
}

fn me_page(state: &Endurance, ucid: ConnectionId, cx: &Context<'_>) -> Option<usize> {
    let conn = cx.world().connection(ucid)?;
    let idx = state
        .standings
        .iter()
        .position(|row| row.username.eq_ignore_ascii_case(&conn.uname))?;
    Some(idx / TOP_PER_PAGE)
}

fn view(
    state: &Endurance,
    ucid: ConnectionId,
    ui: &mut Ui<'_, Msg>,
    cx: &Context<'_>,
) -> Option<Node<Msg>> {
    let _ = cx.world().connection(ucid)?;
    let status = match state.phase {
        Phase::Running => state.ends_at_instant.map_or_else(
            || "^2Live".to_owned(),
            |deadline| {
                let left = ui.countdown_every(deadline, Duration::from_secs(60));
                let mins = left.as_secs().div_ceil(60);
                format!("^7{}h {:02}m left", mins / 60, mins % 60)
            },
        ),
        Phase::Finalizing => "^3Finishing...".to_owned(),
        Phase::Finished => "^2Finished".to_owned(),
    };
    let topbar = if let Some(bar) = state.garage_ui.bar(ucid, &state.combo.meta, cx) {
        garage_bar_view(bar, Some(status), |step| Msg::GarageVariant(ucid, step))
    } else {
        let in_lobby = cx.world().session().is_none();
        let right = if in_lobby {
            GARAGE_RIGHT_INSET
        } else {
            RIGHT_INSET
        };
        let personal = cx
            .world()
            .connection(ucid)
            .and_then(|conn| {
                state
                    .standings
                    .iter()
                    .enumerate()
                    .find(|(_, row)| row.username.eq_ignore_ascii_case(&conn.uname))
                    .map(|(idx, row)| format!(" ^8| ^3P{} ^2{}L", idx + 1, row.laps_done))
            })
            .unwrap_or_default();

        let text = format!("^3{} ^8| {status}{personal}", state.event.name);
        let style = BtnStyle::default().light().white();
        ui::text(text, style)
            .position_fixed()
            .top(0)
            .right(right)
            .w(WIDTH.max(46))
            .h(BUTTON_HEIGHT)
    };

    let mut root = ui::container().with_child(topbar);
    let dialog = match state.dialogs.get(&ucid) {
        Some(OpenDialog::Help) => Some(render_help(state, ucid)),
        Some(OpenDialog::Cars(page)) => {
            let cars_page = cars::build_page(&state.combo.meta, *page);
            Some(cars::render(
                &cars_page,
                |p| Msg::CarsPage(ucid, p),
                Msg::CloseDialog(ucid),
            ))
        }
        Some(OpenDialog::Top(page)) => Some(render_top(state, ucid, *page, cx)),
        None => None,
    };
    if let Some(dialog) = dialog {
        root = root.with_child(dialog);
    }
    Some(root)
}

fn render_help(state: &Endurance, ucid: ConnectionId) -> Node<Msg> {
    let mut dialog = Dialog::new(format!("{} help", state.event.name))
        .width(104)
        .line("Select a command to run it.");
    for (cmd, label) in [
        (
            Cmd::Cars,
            "!cars / !track - Event vehicles and setup requirements",
        ),
        (Cmd::Top, "!top - Event leaderboard from #1"),
        (Cmd::Rank, "!rank - Event leaderboard at your position"),
    ] {
        dialog = dialog.choice(label, Msg::HelpCommand(ucid, cmd));
    }
    dialog.close(Msg::CloseDialog(ucid)).build()
}

fn render_top(
    state: &Endurance,
    ucid: ConnectionId,
    requested_page: usize,
    cx: &Context<'_>,
) -> Node<Msg> {
    let me_uname = cx
        .world()
        .connection(ucid)
        .map_or("", |conn| conn.uname.as_str());
    let me_idx = state
        .standings
        .iter()
        .position(|row| row.username.eq_ignore_ascii_case(me_uname));
    let my_page = me_idx.map(|idx| idx / TOP_PER_PAGE);
    let (page, pages) = paginate(state.standings.len(), TOP_PER_PAGE, requested_page);

    let mut dialog = Dialog::new(format!("{} - Leaderboard", state.event.name))
        .width(TOP_DIALOG_WIDTH)
        .child(table_header(&[
            (TOP_COLS[0], Align::Center, "Pos"),
            (TOP_COLS[1], Align::Left, "Driver"),
            (TOP_COLS[2], Align::Right, "Laps"),
            (TOP_COLS[3], Align::Right, "Total"),
            (TOP_COLS[4], Align::Right, "Best lap"),
        ]));

    if state.standings.is_empty() {
        dialog = dialog.line("No laps recorded yet - complete a lap to appear here!");
    } else {
        let start = page * TOP_PER_PAGE;
        for (offset, row) in state
            .standings
            .iter()
            .skip(start)
            .take(TOP_PER_PAGE)
            .enumerate()
        {
            let style = if row.username.eq_ignore_ascii_case(me_uname) {
                BtnStyle::default().yellow()
            } else {
                BtnStyle::default().white()
            };
            let pos = (start + offset + 1).to_string();
            let laps = row.laps_done.to_string();
            let total = format_total_time(row.total_time_ms);
            let best = row.best_lap_ms.to_string();
            dialog = dialog.child(table_row_styled(
                offset,
                &[
                    (TOP_COLS[0], Align::Center, &pos, style),
                    (TOP_COLS[1], Align::Left, &row.display_name, style),
                    (TOP_COLS[2], Align::Right, &laps, style),
                    (TOP_COLS[3], Align::Right, &total, style),
                    (TOP_COLS[4], Align::Right, &best, style),
                ],
            ));
        }
        if my_page.is_none() {
            dialog = dialog
                .child(ui::container().h(1))
                .line("You haven't completed a lap in this event yet.");
        }
    }

    if pages > 1 {
        dialog = dialog
            .pagination(page, pages, |p| Msg::TopPage(ucid, p))
            .footer_button("Top", (page > 0).then_some(Msg::TopPage(ucid, 0)))
            .footer_button(
                "Me",
                my_page
                    .filter(|&target| target != page)
                    .map(|_| Msg::TopMe(ucid)),
            );
    }

    dialog.close(Msg::CloseDialog(ucid)).build()
}

fn announce_finish(name: &str, standings: &[EventStanding]) -> Effects<Msg> {
    let mut effects = Effects::new().message(
        format!("^2{name} has finished! ^7Final podium:"),
        ConnectionId::ALL,
    );
    for (idx, row) in standings.iter().take(3).enumerate() {
        let pos = idx + 1;
        effects = effects.message(
            format!(
                "^3P{pos}: ^7{} ^8- ^2{} lap{} ^8(best {})",
                row.display_name,
                row.laps_done,
                if row.laps_done == 1 { "" } else { "s" },
                row.best_lap_ms,
            ),
            ConnectionId::ALL,
        );
    }
    effects
}

pub(super) fn format_total_time(ms: Milliseconds) -> String {
    let total = ms.as_millis();
    if total < 3_600_000 {
        return ms.to_string();
    }
    let hours = total / 3_600_000;
    let mins = (total % 3_600_000) / 60_000;
    let secs = (total % 60_000) / 1_000;
    let rem = total % 1_000;
    format!("{hours}h{mins:02}:{secs:02}.{rem:03}")
}
