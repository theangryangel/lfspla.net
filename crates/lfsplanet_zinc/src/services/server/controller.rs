//! Select one set of services from the persisted active event.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use anyhow::{Context, bail};
use insim::insim::{Mst, VtnAction};
use insim_extra::kitcar::{
    Host, director::RaceDirector, host::ServiceHandle, services::no_vote::NoVote,
};
use sea_orm::DatabaseConnection;
use tokio::sync::mpsc;

use super::{
    announcer::Announcer,
    control::{self, Action, Request},
    idle::Idle,
    motd::Motd,
    rotation::DbRotation,
    store::Store,
    zinc::{self, licence::Ladder},
};
use crate::{ZincSettings, models::event, services::events};

pub(super) enum Prepared {
    Zinc {
        ladder: Ladder,
        rotation: DbRotation,
        announcer: Option<Announcer>,
    },
    Idle {
        event_id: i64,
    },
}

impl Prepared {
    fn event_id(&self) -> Option<i64> {
        match self {
            Self::Zinc { .. } => None,
            Self::Idle { event_id } => Some(*event_id),
        }
    }
}

/// Prepare only the selected mode: Idle does not need a seeded Zinc catalogue.
pub(super) async fn prepare(
    settings: &ZincSettings,
    database: &DatabaseConnection,
    event: Option<event::Model>,
) -> anyhow::Result<Prepared> {
    if let Some(event) = event {
        events::validate(&event)?;
        return Ok(Prepared::Idle { event_id: event.id });
    }
    let ladder = Ladder::load(database).await?;
    let rotation = DbRotation::new(database.clone(), settings.practice_duration());
    rotation.ensure_ready().await?;
    let announcer = settings
        .announcer
        .as_ref()
        .map(Announcer::new)
        .transpose()?;
    Ok(Prepared::Zinc {
        ladder,
        rotation,
        announcer,
    })
}

struct Running {
    event_id: Option<i64>,
    services: Vec<ServiceHandle>,
}

async fn start(
    host: &Host,
    prepared: Prepared,
    settings: &ZincSettings,
    store: &Store,
    enabled: &Arc<AtomicBool>,
) -> anyhow::Result<Running> {
    let event_id = prepared.event_id();
    let mut services = Vec::new();
    match prepared {
        Prepared::Idle { .. } => {
            host.sender().send(Mst::new("/end")).await?;
            services.push(host.start(Idle).await?);
        }
        Prepared::Zinc {
            ladder,
            rotation,
            announcer,
        } => {
            host.start_director(
                RaceDirector::new(rotation.clone()).auto_restart(settings.restart_after()),
            )
            .await?;
            services.push(
                host.start(zinc::router(
                    zinc::Zinc::new(ladder)
                        .with_store(store.clone())
                        .with_rotation(rotation)
                        .with_enabled(Arc::clone(enabled))
                        .with_motd(settings.motd.as_ref().map(Motd::new)),
                ))
                .await?,
            );
            if let Some(announcer) = announcer {
                services.push(host.start(announcer).await?);
            }
            services.push(
                host.start(
                    NoVote::new([VtnAction::Restart, VtnAction::Qualify]).message(
                        "^3Sorry, no restart or qualifying votes here - races restart on their own",
                    ),
                )
                .await?,
            );
            enabled.store(true, Ordering::SeqCst);
        }
    }
    tracing::info!(?event_id, "server mode started");
    Ok(Running { event_id, services })
}

pub(super) async fn run(
    mut host: Host,
    settings: &ZincSettings,
    database: &DatabaseConnection,
    prepared: Prepared,
    store: Store,
) -> anyhow::Result<()> {
    let result = drive(&mut host, settings, database, prepared, &store).await;
    // Also stop partial installations on failure; dropping a service handle does
    // not stop it. Shutdown flushes Zinc results before the writer is drained.
    let shutdown = host.shutdown().await;
    result?;
    shutdown?;
    Ok(())
}

async fn drive(
    host: &mut Host,
    settings: &ZincSettings,
    database: &DatabaseConnection,
    prepared: Prepared,
    store: &Store,
) -> anyhow::Result<()> {
    let enabled = Arc::new(AtomicBool::new(false));
    let (requests, mut request_rx) = mpsc::channel(16);
    let _control = host
        .start(control::router(requests, Arc::clone(&enabled)))
        .await?;
    let mut running = start(host, prepared, settings, store, &enabled).await?;
    let mut poll = tokio::time::interval(Duration::from_secs(2));
    poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let shutdown = super::shutdown_signal();
    tokio::pin!(shutdown);
    let mut last_error = None;
    loop {
        let request = tokio::select! {
            result = host.closed() => {
                result?;
                bail!("InSim connection closed; restart to reconnect");
            }
            () = &mut shutdown => return Ok(()),
            _ = poll.tick() => None,
            Some(request) = request_rx.recv() => Some(request),
        };
        if let Some(Request { action, reply }) = request {
            let result = request_action(action, settings, database).await;
            if let Err(error) = result {
                let _ = reply.send(format!("^1{error:#}"));
                continue;
            }
            let result = reconcile(host, settings, database, store, &enabled, &mut running).await;
            let text = match result {
                Ok(()) => {
                    last_error = None;
                    status(&running)
                }
                Err(error) => {
                    if running.services.is_empty() {
                        return Err(error);
                    }
                    let error = format!("{error:#}");
                    last_error = Some(error.clone());
                    format!("^1Mode change pending: {error}; {}", status(&running))
                }
            };
            let _ = reply.send(text);
        } else if let Err(error) =
            reconcile(host, settings, database, store, &enabled, &mut running).await
        {
            if running.services.is_empty() {
                return Err(error);
            }
            let error = format!("{error:#}");
            if last_error.as_ref() != Some(&error) {
                tracing::error!(%error, "could not apply desired event; will retry");
                last_error = Some(error);
            }
        } else {
            last_error = None;
        }
    }
}

fn status(running: &Running) -> String {
    running.event_id.as_ref().map_or_else(
        || "^2Normal Zinc is running".into(),
        |id| format!("^3Active event: {id} (idle)"),
    )
}

async fn request_action(
    action: Action,
    settings: &ZincSettings,
    database: &DatabaseConnection,
) -> anyhow::Result<()> {
    match action {
        Action::Idle => {
            anyhow::ensure!(
                events::active(database, &settings.server_id)
                    .await?
                    .is_none(),
                "stop the active event first"
            );
            let event = events::create_idle(database, &settings.server_id).await?;
            events::start(database, &settings.server_id, event.id).await?;
        }
        Action::Start(id) => events::start(database, &settings.server_id, id).await?,
        Action::Stop => events::stop(database, &settings.server_id).await?,
        Action::Status => {}
    }
    Ok(())
}

async fn reconcile(
    host: &Host,
    settings: &ZincSettings,
    database: &DatabaseConnection,
    store: &Store,
    enabled: &Arc<AtomicBool>,
    running: &mut Running,
) -> anyhow::Result<()> {
    let desired = events::active(database, &settings.server_id).await?;
    if desired.as_ref().map(|event| event.id) == running.event_id {
        return Ok(());
    }
    let prepared = prepare(settings, database, desired)
        .await
        .context("could not prepare selected mode")?;
    enabled.store(false, Ordering::SeqCst);
    host.stop_director().await?;
    for service in running.services.drain(..) {
        service.stop().await;
    }
    // Once teardown starts, a failed installation must restart the process,
    // rather than pretending the previous service is still running.
    *running = start(host, prepared, settings, store, enabled).await?;
    Ok(())
}

#[cfg(test)]
mod database_tests {
    use super::*;
    use crate::services::catalogue::{self, SourceCombo, SourceTrack, SourceVehicles};
    use sea_orm::{SqlxPostgresConnector, TransactionTrait};

    #[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
    #[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
    async fn idle_switches_to_zinc_and_back_without_reconnecting(
        pool: sqlx::PgPool,
    ) -> anyhow::Result<()> {
        tokio::time::timeout(Duration::from_secs(20), async {
            let database = SqlxPostgresConnector::from_sqlx_postgres_pool(pool);
            let settings = ZincSettings {
                announcer: None,
                ..Default::default()
            };
            let event_id = events::create_idle(&database, &settings.server_id).await?.id;
            events::start(&database, &settings.server_id, event_id).await?;
            let selected = events::active(&database, &settings.server_id).await?;
            let prepared = prepare(&settings, &database, selected).await?;

            let (session, mut lfs) = insim::test::pair().await;
            let drain = tokio::spawn(async move { while lfs.recv().await.is_some() {} });
            let host = Host::spawn(session);
            let enabled = Arc::new(AtomicBool::new(false));
            let store = Store::default();
            let mut running = start(&host, prepared, &settings, &store, &enabled).await?;

            // A failed return to Zinc leaves Idle intact and retries later.
            events::stop(&database, &settings.server_id).await?;
            assert!(
                reconcile(&host, &settings, &database, &store, &enabled, &mut running)
                    .await
                    .is_err()
            );
            assert_eq!(running.event_id, Some(event_id));
            assert!(!enabled.load(Ordering::SeqCst));

            lfsplanet_core::catalogue::fixtures::tracks(&database).await?;
            lfsplanet_core::catalogue::fixtures::vehicles(&database).await?;
            let vehicles = SourceVehicles {
                source: "vehicles.yaml".into(),
                definition: serde_saphyr::from_str(
                    "classes:\n  - name: Starter\n    vehicles:\n      - vehicle: UF1\n",
                )?,
            };
            let track = SourceTrack {
                source: "so1.yaml".into(),
                definition: serde_saphyr::from_str("track: SO1\n")?,
            };
            let combo = SourceCombo {
                source: "so1.yaml".into(),
                definition: serde_saphyr::from_str(
                    "track: so1\nlength: { laps: 3 }\nvehicles: [uf1]\n",
                )?,
            };
            let tx = database.begin().await?;
            catalogue::apply(&tx, &[vehicles], &[track], &[combo]).await?;
            tx.commit().await?;
            reconcile(&host, &settings, &database, &store, &enabled, &mut running).await?;
            assert!(running.event_id.is_none());
            assert!(enabled.load(Ordering::SeqCst));

            events::start(&database, &settings.server_id, event_id).await?;
            reconcile(&host, &settings, &database, &store, &enabled, &mut running).await?;
            assert_eq!(running.event_id, Some(event_id));
            assert!(!enabled.load(Ordering::SeqCst));
            // A fresh process sees the same desired mode.
            let restored = prepare(
                &settings,
                &database,
                events::active(&database, &settings.server_id).await?,
            )
            .await?;
            assert!(matches!(restored, Prepared::Idle { event_id: restored_id } if restored_id == event_id));
            host.shutdown().await?;
            drain.await?;
            anyhow::Ok(())
        })
        .await?
    }
}
