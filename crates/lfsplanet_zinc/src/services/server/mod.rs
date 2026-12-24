//! Live ZINC InSim server: startup checks, connection lifecycle, event
//! supervisor, and in-game rules/UI.
//!
//! Driver records, `!rank` and `!top` are loaded on demand from PostgreSQL so
//! ZINC only holds currently connected players in memory. Finished races are
//! written whole via [`store::Store`]. The combo rotation is loaded from
//! PostgreSQL (seeded via `lfsplanet seed`).
//!
//! Special events (e.g. 24h endurance) are started and ended manually by an
//! admin via [`event::control`] (`!event start <id>` / `!event end`). While an
//! event is active in PostgreSQL, the supervisor boots that event's Kitcar
//! service instead of normal ZINC — including automatically after a crash or
//! restart.

mod announcer;
pub(crate) mod event;
pub(crate) mod guard;
pub(crate) mod idle;
mod motd;
mod replays;
mod rotation;
pub(crate) mod store;
mod ui;
pub(crate) mod zinc;

use std::{sync::Arc, time::Duration};

use anyhow::{Context, anyhow, bail};
use insim::{
    Session,
    identifiers::{ConnectionId, RequestId},
    insim::{Isi, IsiFlags, Mtc, VtnAction},
};
use insim_extra::kitcar::{Host, error::HostError, host::ServiceHandle, services::no_vote::NoVote};
use object_store::ObjectStore;
use sea_orm::DatabaseConnection;
use time::OffsetDateTime;
use tokio::sync::mpsc;

use self::event::SupervisorCommand;
use crate::{ZincSettings, models::event as zinc_event};

/// How long to wait for LFS to accept the connection.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// How long to let queued races finish writing after LFS disconnects.
const WRITER_DRAIN_TIMEOUT: Duration = Duration::from_secs(10);

/// Verify seeded combos, connect to LFS, and run ZINC (or any active special
/// event) until the connection closes.
pub async fn run(
    settings: &ZincSettings,
    database: &DatabaseConnection,
    object_store: Arc<dyn ObjectStore>,
) -> anyhow::Result<()> {
    let announcer = settings
        .announcer
        .as_ref()
        .map(announcer::Announcer::new)
        .transpose()?;
    let rotation = rotation::DbRotation::new(
        database.clone(),
        settings.practice_duration(),
        settings.restart_after(),
    );
    rotation.ensure_ready().await?;
    let replay_fetcher = settings
        .replay_base_url
        .as_deref()
        .map(|base_url| replays::ReplayFetcher::new(database.clone(), object_store, base_url))
        .transpose()?;
    let (store, writer) = store::Store::spawn(database.clone(), replay_fetcher);

    let address = settings.insim_address.as_str();
    let stream = tokio::time::timeout(CONNECT_TIMEOUT, tokio::net::TcpStream::connect(address))
        .await
        .with_context(|| format!("timed out connecting to InSim at {address}"))?
        .with_context(|| format!("failed to connect to InSim at {address}"))?;
    stream.set_nodelay(true)?;
    let isi = Isi {
        reqi: RequestId(1),
        iname: "zinc".into(),
        prefix: '!',
        admin: settings.admin_password.clone().unwrap_or_default(),
        // LFS asks ZINC before anyone takes the track, so it can verify the
        // combo's allowed vehicle, setup handicaps, and tyres. LFS waits for
        // the answer, so joins stall if ZINC stops answering.
        // CON reports contact between cars, and OBH objects hit.
        flags: IsiFlags::REQ_JOIN | IsiFlags::CON | IsiFlags::OBH,
        ..Isi::default()
    };
    let session = Session::tcp(stream)?
        .handshake(isi)
        .await
        .context("InSim handshake failed")?;
    tracing::info!(address, "connected to InSim");

    let mut host = Host::spawn(session);
    let _announcer = match announcer {
        Some(announcer) => Some(host.start(announcer).await?),
        None => None,
    };
    // A restart or qualifying vote would cut across the director's rotation.
    // Voting to end the race is fine: the director moves on from there.
    let _no_vote = host
        .start(
            NoVote::new([VtnAction::Restart, VtnAction::Qualify]).message(
                "^3Sorry, no restart or qualifying votes here - races restart on their own",
            ),
        )
        .await?;
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel();
    let _event_control = host
        .start(event::control::router(event::control::EventControl::new(
            cmd_tx,
        )))
        .await?;

    let mut active =
        Some(boot_desired_service(&host, database, &store, &rotation, settings).await?);
    let mut is_idle = false;

    let closed = loop {
        tokio::select! {
            result = host.closed() => {
                drop(host);
                break result;
            }
            () = shutdown_signal() => {
                tracing::info!("shutting down ZINC");
                break host.shutdown().await;
            }
            Some(cmd) = cmd_rx.recv() => {
                handle_supervisor_command(
                    cmd,
                    &host,
                    &mut active,
                    &mut is_idle,
                    database,
                    &store,
                    &rotation,
                    settings,
                )
                .await;
            }
        }
    };
    drop(store);
    if tokio::time::timeout(WRITER_DRAIN_TIMEOUT, writer)
        .await
        .is_err()
    {
        tracing::warn!("gave up waiting for the zinc writer to finish");
    }
    closed?;
    Ok(())
}

/// Boot either the currently active special event (priority) or normal ZINC.
async fn boot_desired_service(
    host: &Host,
    database: &DatabaseConnection,
    store: &store::Store,
    rotation: &rotation::DbRotation,
    settings: &ZincSettings,
) -> anyhow::Result<ServiceHandle> {
    if let Some(active_event) = zinc_event::Model::find_active(database).await? {
        let resume: anyhow::Result<ServiceHandle> = async {
            let config = active_event.parsed_config()?;
            let venue = event::load_venue(database, &active_event.id, &config).await?;
            event::start_service(host, active_event.clone(), &config, venue, database.clone()).await
        }
        .await;
        match resume {
            Ok(handle) => {
                tracing::info!(event = %active_event.id, "resuming active special event");
                return Ok(handle);
            }
            Err(error) => {
                tracing::error!(
                    event = %active_event.id,
                    error = format!("{error:#}"),
                    "failed to resume active event; falling back to ZINC"
                );
            }
        }
    }
    Ok(start_zinc(host, store, rotation, settings).await?)
}

async fn start_zinc(
    host: &Host,
    store: &store::Store,
    rotation: &rotation::DbRotation,
    settings: &ZincSettings,
) -> Result<ServiceHandle, HostError> {
    host.start(zinc::router(
        zinc::Zinc::new()
            .with_store(store.clone())
            .with_rotation(rotation.clone())
            .with_motd(settings.motd.as_ref().map(motd::Motd::new)),
    ))
    .await
}

#[allow(clippy::too_many_arguments)]
async fn handle_supervisor_command(
    cmd: SupervisorCommand,
    host: &Host,
    active: &mut Option<ServiceHandle>,
    is_idle: &mut bool,
    database: &DatabaseConnection,
    store: &store::Store,
    rotation: &rotation::DbRotation,
    settings: &ZincSettings,
) {
    let (ucid, reply) = match cmd {
        SupervisorCommand::StartEvent { id, ucid } => (
            ucid,
            start_event_cmd(host, active, is_idle, database, &id).await,
        ),
        SupervisorCommand::EndEvent { ucid } => (
            ucid,
            end_event_cmd(host, active, is_idle, database, store, rotation, settings).await,
        ),
        SupervisorCommand::Status { ucid } => (ucid, status_event_cmd(database, *is_idle).await),
        SupervisorCommand::List { ucid } => (ucid, list_events_cmd(database).await),
        SupervisorCommand::ToggleIdle { ucid } => (
            ucid,
            toggle_idle_cmd(host, active, is_idle, database, store, rotation, settings).await,
        ),
    };
    let text = match reply {
        Ok(msg) => msg,
        Err(err) => format!("^1{err}"),
    };
    send_chat(host, ucid, text).await;
}

async fn start_event_cmd(
    host: &Host,
    active: &mut Option<ServiceHandle>,
    is_idle: &mut bool,
    database: &DatabaseConnection,
    id: &str,
) -> anyhow::Result<String> {
    let existing = zinc_event::Model::find_by_slug(database, id)
        .await
        .context("Failed to load event")?
        .ok_or_else(|| anyhow!("Unknown event '{id}'"))?;
    let config = existing.parsed_config().context("Event failed to load")?;
    let venue = event::load_venue(database, &existing.id, &config)
        .await
        .context("Event failed to load")?;
    let activated =
        zinc_event::Model::activate(database, &existing.id, OffsetDateTime::now_utc()).await?;
    tracing::info!(
        event = %activated.id,
        format = config.format_name(),
        "starting special event"
    );
    if let Some(old) = active.take() {
        old.stop().await;
    }
    match event::start_service(host, activated.clone(), &config, venue, database.clone()).await {
        Ok(handle) => {
            *active = Some(handle);
            *is_idle = false;
            Ok(format!(
                "^2Started event '{}' ({})",
                activated.name, activated.id
            ))
        }
        Err(error) => {
            tracing::error!(
                error = format!("{error:#}"),
                "failed to start event service"
            );
            let _ = zinc_event::Model::deactivate(database, &activated.id).await;
            bail!("Failed to start event service: {error}");
        }
    }
}

async fn end_event_cmd(
    host: &Host,
    active: &mut Option<ServiceHandle>,
    is_idle: &mut bool,
    database: &DatabaseConnection,
    store: &store::Store,
    rotation: &rotation::DbRotation,
    settings: &ZincSettings,
) -> anyhow::Result<String> {
    let Some(active_event) = zinc_event::Model::find_active(database)
        .await
        .context("Failed to check active event")?
    else {
        return Ok("^3No event is currently active.".to_owned());
    };
    if let Some(old) = active.take() {
        old.stop().await;
    }
    // Mark finished if not already finished (e.g. early `!event end`).
    if active_event.finished_at.is_none()
        && let Err(error) =
            event::finish_event(database, &active_event.id, OffsetDateTime::now_utc()).await
    {
        tracing::error!(
            event = %active_event.id,
            error = format!("{error:#}"),
            "failed to mark event finished on manual !event end"
        );
    }
    let _ = zinc_event::Model::deactivate(database, &active_event.id)
        .await
        .context("Failed to deactivate event")?;
    tracing::info!(event = %active_event.id, "ended special event; returning to ZINC");
    let handle = start_zinc(host, store, rotation, settings)
        .await
        .inspect_err(|error| tracing::error!(%error, "failed to restart ZINC service after event"))
        .context("Failed to restart ZINC after event")?;
    *active = Some(handle);
    *is_idle = false;
    Ok(format!(
        "^2Ended event '{}'. Returning to ZINC.",
        active_event.id
    ))
}

async fn toggle_idle_cmd(
    host: &Host,
    active: &mut Option<ServiceHandle>,
    is_idle: &mut bool,
    database: &DatabaseConnection,
    store: &store::Store,
    rotation: &rotation::DbRotation,
    settings: &ZincSettings,
) -> anyhow::Result<String> {
    if *is_idle {
        if let Some(old) = active.take() {
            old.stop().await;
        }
        let handle = start_zinc(host, store, rotation, settings)
            .await
            .context("Failed to resume ZINC")?;
        *active = Some(handle);
        *is_idle = false;
        tracing::info!("exited idle mode; resumed ZINC");
        return Ok("^2Resumed ZINC.".to_owned());
    }

    if let Some(ev) = zinc_event::Model::find_active(database)
        .await
        .context("Failed to check active event")?
    {
        bail!(
            "Event '{}' is currently active; run !event end first",
            ev.id
        );
    }

    if let Some(old) = active.take() {
        old.stop().await;
    }
    let handle = host
        .start(idle::router())
        .await
        .context("Failed to start idle service")?;
    *active = Some(handle);
    *is_idle = true;
    tracing::info!("entered idle mode");
    Ok("^3Server is now idle (ZINC paused). Run !idle again to resume ZINC.".to_owned())
}

async fn status_event_cmd(database: &DatabaseConnection, is_idle: bool) -> anyhow::Result<String> {
    if is_idle {
        return Ok("^7Server is currently idle (run !idle to resume ZINC).".to_owned());
    }
    let Some(ev) = zinc_event::Model::find_active(database)
        .await
        .context("Failed to query events")?
    else {
        return Ok("^7No special event active (running ZINC).".to_owned());
    };
    let state = if ev.finished_at.is_some() {
        "finished (awaiting !event end)".to_owned()
    } else if let Some(ends_at) = ev.ends_at {
        let secs = (ends_at - OffsetDateTime::now_utc()).whole_seconds().max(0);
        format!("running ({}h {:02}m left)", secs / 3600, (secs % 3600) / 60)
    } else {
        "running".to_owned()
    };
    Ok(format!(
        "^3Active event: ^7{} ({}) ^8- {state}",
        ev.name, ev.id
    ))
}

async fn list_events_cmd(database: &DatabaseConnection) -> anyhow::Result<String> {
    let events = zinc_event::Model::list_all(database)
        .await
        .context("Failed to list events")?;
    if events.is_empty() {
        return Ok("^7No special events defined.".to_owned());
    }
    let summary: Vec<String> = events
        .into_iter()
        .map(|ev| {
            let tag = if ev.active {
                " [ACTIVE]"
            } else if ev.finished_at.is_some() {
                " [DONE]"
            } else {
                ""
            };
            let format = ev
                .parsed_config()
                .map_or("unknown", |cfg| cfg.format_name());
            format!("{} ({format}){tag}", ev.id)
        })
        .collect();
    Ok(format!("^3Events: ^7{}", summary.join(", ")))
}

async fn send_chat(host: &Host, ucid: ConnectionId, text: impl Into<String>) {
    let _ = host
        .sender()
        .send(Mtc {
            ucid,
            text: text.into(),
            ..Mtc::default()
        })
        .await;
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut signal) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            let _ = signal.recv().await;
        } else {
            std::future::pending::<()>().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {}
        () = terminate => {}
    }
}
