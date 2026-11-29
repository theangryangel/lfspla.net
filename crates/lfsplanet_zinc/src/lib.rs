//! ZINC Is Not CTRA: a small tribute to the community-run LFS network whose
//! points and licence system made clean public racing work. Not affiliated.
//!
//! - Races rotate through the configured combos (`zinc.combos`), reshuffled
//!   each pass, restarting shortly after the winner.
//! - A confirmed, clean result (`Res` without a disqualification) earns a point.
//! - Yellow flags and collisions are counted, but only while you're racing.
//! - A topbar pinned to every screen shows the race, points, rank and the next
//!   car to unlock.
//! - A message of the day greets everyone as they connect, until they close it.
//! - `!top` opens the leaderboard, `!rank` a card with your standing, and
//!   `!clock` a ticking clock.
//! - Each point unlocks more cars on the licence ladder. Drivers keep every
//!   car they unlock.
//!
//! Rounds, results, points and incidents are written to the database as they
//! happen (see [`record`]), and standings are loaded from it at startup. The
//! configured tracks and vehicles are checked against the catalogue before
//! connecting. The host's `RaceDirector`
//! runs the rotation, and ZINC's rules run as a `Router` that reads it for the
//! topbar.

pub mod catalogue;
mod clock;
pub mod models;
mod race;
pub mod race_length;
mod rank;
pub mod record;
pub mod settings;
pub mod standings;
pub mod stats;
mod top;
mod topbar;
mod zinc;

use std::time::Duration;

use anyhow::Context;
use insim::{
    Session,
    identifiers::RequestId,
    insim::{Isi, IsiFlags, VtnAction},
};
use insim_extra::kitcar::{Host, director::RaceDirector, services::no_vote::NoVote};
use sea_orm::DatabaseConnection;

pub use settings::ZincSettings;

/// How long to wait for LFS to accept the connection.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// How long to let queued records finish writing after LFS disconnects.
const WRITER_DRAIN_TIMEOUT: Duration = Duration::from_secs(10);

/// Check `settings`, connect to LFS, and run ZINC until the connection closes.
pub async fn run(settings: &ZincSettings, database: &DatabaseConnection) -> anyhow::Result<()> {
    settings.validate()?;
    catalogue::check(database, settings).await?;
    let drivers = standings::load(database).await?;
    tracing::info!(drivers = drivers.len(), "standings loaded");
    let (recorder, writer) = record::spawn(database.clone());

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
    let director = RaceDirector::new(settings.rotation()).auto_restart(settings.restart_after());
    host.start_director(director).await?;
    let _zinc = host
        .start(zinc::router(
            zinc::Zinc::new(settings.ladder())
                .with_drivers(drivers)
                .with_recorder(recorder),
        ))
        .await?;
    // A restart or qualifying vote would cut across the director's rotation.
    // Voting to end the race is fine: the director moves on from there.
    let _no_vote = host
        .start(
            NoVote::new([VtnAction::Restart, VtnAction::Qualify]).message(
                "^3Sorry, no restart or qualifying votes here - races restart on their own",
            ),
        )
        .await?;
    let _motd = match &settings.motd {
        Some(motd) => Some(host.start(motd.to_motd()).await?),
        None => None,
    };

    let closed = host.closed().await;
    // Dropping the host drops ZINC's recorder, so the writer finishes what's
    // queued and stops.
    drop(host);
    if tokio::time::timeout(WRITER_DRAIN_TIMEOUT, writer)
        .await
        .is_err()
    {
        tracing::warn!("gave up waiting for the zinc writer to finish");
    }
    closed?;
    Ok(())
}
