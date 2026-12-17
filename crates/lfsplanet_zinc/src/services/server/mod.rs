//! Live ZINC InSim server: startup checks, connection lifecycle, and in-game
//! rules/UI.
//!
//! Driver records, `!rank` and `!top` are loaded on demand from PostgreSQL so
//! ZINC only holds currently connected players in memory. Finished races are
//! written whole via [`store::Store`]. The licence ladder and combo rotation
//! are loaded from PostgreSQL (seeded via `lfsplanet seed`).

mod announcer;
mod motd;
mod replays;
mod rotation;
pub(crate) mod store;
mod ui;
pub(crate) mod zinc;

use std::{sync::Arc, time::Duration};

use anyhow::Context;
use insim::{
    Session,
    identifiers::RequestId,
    insim::{Isi, IsiFlags, VtnAction},
};
use insim_extra::kitcar::{Host, director::RaceDirector, services::no_vote::NoVote};
use object_store::ObjectStore;
use sea_orm::DatabaseConnection;

use crate::ZincSettings;

/// How long to wait for LFS to accept the connection.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// How long to let queued races finish writing after LFS disconnects.
const WRITER_DRAIN_TIMEOUT: Duration = Duration::from_secs(10);

/// Load the seeded ladder and combos, connect to LFS, and run ZINC until the
/// connection closes.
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
    let ladder = zinc::licence::Ladder::load(database).await?;
    let rotation = rotation::DbRotation::new(database.clone(), settings.practice_duration());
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
        // LFS asks ZINC before anyone takes the track, so it can check their
        // licence. LFS waits for the answer, so joins stall if ZINC stops
        // answering.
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
    // No car restrictions here: the ZINC service licenses each driver's cars.
    let director = RaceDirector::new(rotation.clone()).auto_restart(settings.restart_after());
    host.start_director(director).await?;
    let _zinc = host
        .start(zinc::router(
            zinc::Zinc::new(ladder)
                .with_store(store)
                .with_rotation(rotation)
                .with_motd(settings.motd.as_ref().map(motd::Motd::new)),
        ))
        .await?;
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
    let closed = tokio::select! {
        result = host.closed() => {
            drop(host);
            result
        }
        () = shutdown_signal() => {
            tracing::info!("shutting down ZINC");
            host.shutdown().await
        }
    };
    if tokio::time::timeout(WRITER_DRAIN_TIMEOUT, writer)
        .await
        .is_err()
    {
        tracing::warn!("gave up waiting for the zinc writer to finish");
    }
    closed?;
    Ok(())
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
