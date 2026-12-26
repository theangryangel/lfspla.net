use std::{path::PathBuf, time::Instant};

use insim::{
    Packet,
    core::{track::Track, vehicle::Vehicle},
    identifiers::ConnectionId,
    insim::{RaceLaps, Rst, Sta, StaFlags, TinyType, Vtn, VtnAction},
};
use insim_extra::{
    director::{AllowedVehicle, DirectorCommand, DirectorConfig},
    kitcar::{Context, Input, Service},
    world::World,
};
use lfsplanet_core::{milliseconds::Milliseconds, models::player::Model as Player};
use sea_orm::{DatabaseConnection, SqlxPostgresConnector, TransactionTrait};
use time::OffsetDateTime;

use super::{
    endurance::{self, Endurance},
    finish_event,
};
use crate::{
    models::{
        event as zinc_event,
        event_incident::{self, NewEventIncident},
        event_lap,
        incident::IncidentKind,
        stats::event_standings,
    },
    safety::SafetyMode,
    services::{
        catalogue::{
            self, SourceClasses, SourceEvent, SourceTrack, ZincClassesDefinition,
            ZincEventDefinition, ZincTrackDefinition, validate_events,
        },
        server::rotation::{ZincCombo, ZincComboEntry, ZincComboMeta},
    },
};

fn test_endurance() -> insim_extra::kitcar::services::router::Router<Endurance, endurance::Msg> {
    let event = zinc_event::Model {
        id: "24h-kyoto".into(),
        name: "24h Kyoto".into(),
        config: serde_json::json!({}),
        active: true,
        scheduled_at: None,
        started_at: Some(OffsetDateTime::now_utc()),
        ends_at: Some(OffsetDateTime::now_utc() + time::Duration::hours(24)),
        finished_at: None,
    };
    let combo = ZincCombo {
        config: DirectorConfig::untimed(Track::Ky2)
            .laps(RaceLaps::Practice)
            .vehicles([AllowedVehicle::new(Vehicle::Xfg)]),
        meta: ZincComboMeta {
            combo_id: "24h-kyoto".into(),
            display_name: "Kyoto National".into(),
            author: None,
            safety_mode: SafetyMode::Suspended,
            entries: vec![ZincComboEntry::unrestricted(1, Vehicle::Xfg)],
        },
    };
    endurance::router(Endurance::new(event, combo, DatabaseConnection::default()))
}

#[test]
fn endurance_startup_mid_session_ends_to_lobby_before_applying_director() {
    let mut world = World::new();
    let _ = world.apply(
        &Sta {
            track: Track::Bl1,
            flags: StaFlags::GAME,
            ..Sta::default()
        }
        .into(),
    );
    let _ = world.apply(
        &Rst {
            track: Track::Bl1,
            racelaps: RaceLaps::Laps(5),
            ..Rst::default()
        }
        .into(),
    );
    assert!(world.track().is_some());
    assert!(world.lobby_track().is_none());

    let mut service = test_endurance();
    let cx = Context::new(&world, Instant::now());
    let on_start = service.update(Input::Started, &cx);
    assert!(
        on_start
            .packets_sent()
            .any(|p| matches!(p, Packet::Mst(mst) if mst.msg == "/end")),
        "mid-session start should send /end"
    );
    assert!(
        on_start.director_commands().next().is_none(),
        "mid-session start should wait for lobby before applying director"
    );

    // LFS returns to the lobby; LobbyEntered should now apply the event config.
    let events = world
        .apply(
            &Sta {
                track: Track::Bl1,
                ..Sta::default()
            }
            .into(),
        )
        .events;
    assert!(world.lobby_track().is_some());
    let cx = Context::new(&world, Instant::now());
    let mut applied = false;
    for ev in events {
        let fx = service.update(Input::World(ev), &cx);
        if fx
            .director_commands()
            .any(|cmd| matches!(cmd, DirectorCommand::Apply(cfg) if cfg.track == Track::Ky2))
        {
            applied = true;
        }
    }
    assert!(
        applied,
        "lobby entry should apply the event's director config"
    );
}

#[test]
fn endurance_cancels_all_votes() {
    let world = World::new();
    let mut service = test_endurance();
    let cx = Context::new(&world, Instant::now());

    for action in [VtnAction::End, VtnAction::Restart, VtnAction::Qualify] {
        let fx = service.update(
            Input::Packet(
                Vtn {
                    ucid: ConnectionId(2),
                    action,
                    ..Vtn::default()
                }
                .into(),
            ),
            &cx,
        );
        assert!(
            fx.packets_sent()
                .any(|p| matches!(p, Packet::Tiny(t) if t.subt == TinyType::Vtc))
        );
    }

    // Host-originated actions and VtnAction::None are ignored.
    for vtn in [
        Vtn {
            ucid: ConnectionId::LOCAL,
            action: VtnAction::Restart,
            ..Vtn::default()
        },
        Vtn {
            ucid: ConnectionId(2),
            action: VtnAction::None,
            ..Vtn::default()
        },
    ] {
        let fx = service.update(Input::Packet(vtn.into()), &cx);
        assert!(fx.packets_sent().next().is_none());
    }
}

#[test]
fn catalogue_event_validation_accepts_valid_and_rejects_bad_definitions() {
    let valid: ZincEventDefinition = serde_saphyr::from_str(
        "name: 24h Kyoto\nformat: endurance\ntrack: ky2\nhours: 24\nclasses: [Hatch]\n",
    )
    .unwrap();
    validate_events(&[SourceEvent {
        source: PathBuf::from("assets/zinc/events/24h-kyoto.yaml"),
        definition: valid.clone(),
    }])
    .unwrap();

    // Duplicate id fails.
    assert!(
        validate_events(&[
            SourceEvent {
                source: PathBuf::from("24h-kyoto.yaml"),
                definition: valid.clone(),
            },
            SourceEvent {
                source: PathBuf::from("other/24h-kyoto.yaml"),
                definition: valid,
            },
        ])
        .is_err()
    );

    // Out-of-range hours fails.
    let zero_hours: ZincEventDefinition = serde_saphyr::from_str(
        "name: Too short\nformat: endurance\ntrack: ky2\nhours: 0\nclasses: [Hatch]\n",
    )
    .unwrap();
    assert!(
        validate_events(&[SourceEvent {
            source: PathBuf::from("short.yaml"),
            definition: zero_hours,
        }])
        .is_err()
    );

    // Missing both class/classes and vehicles fails.
    let no_cars: ZincEventDefinition =
        serde_saphyr::from_str("name: No cars\nformat: endurance\ntrack: ky2\nhours: 24\n")
            .unwrap();
    assert!(
        validate_events(&[SourceEvent {
            source: PathBuf::from("nocars.yaml"),
            definition: no_cars,
        }])
        .is_err()
    );
}

async fn setup_db(pool: sqlx::PgPool) -> anyhow::Result<DatabaseConnection> {
    let database = SqlxPostgresConnector::from_sqlx_postgres_pool(pool);
    lfsplanet_core::catalogue::fixtures::tracks(&database).await?;
    lfsplanet_core::catalogue::fixtures::vehicles(&database).await?;
    Ok(database)
}

#[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
#[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
async fn endurance_event_persists_laps_and_marks_finished(
    pool: sqlx::PgPool,
) -> anyhow::Result<()> {
    let database = setup_db(pool).await?;

    let classes: ZincClassesDefinition =
        serde_saphyr::from_str("classes:\n  - name: Hatch\n    vehicles:\n      - vehicle: XFG\n")?;
    let track: ZincTrackDefinition = serde_saphyr::from_str("track: KY2\n")?;
    let event_def: ZincEventDefinition = serde_saphyr::from_str(
        "name: 24h Kyoto\nformat: endurance\ntrack: ky2\nhours: 24\nclasses: [Hatch]\n",
    )?;

    let tx = database.begin().await?;
    let _ = catalogue::apply(
        &tx,
        &[SourceClasses {
            source: PathBuf::from("classes.yaml"),
            definition: classes,
        }],
        &[SourceTrack {
            source: PathBuf::from("ky2.yaml"),
            definition: track,
        }],
    )
    .await?;
    let events_applied = catalogue::apply_events(
        &tx,
        &[SourceEvent {
            source: PathBuf::from("24h-kyoto.yaml"),
            definition: event_def,
        }],
    )
    .await?;
    tx.commit().await?;
    assert_eq!(events_applied, vec!["24h-kyoto"]);

    let now = OffsetDateTime::now_utc();
    let active = zinc_event::Model::activate(&database, "24h-kyoto", now).await?;
    assert!(active.active);
    assert!(zinc_event::Model::find_active(&database).await?.is_some());

    // Activating again while active fails.
    assert!(
        zinc_event::Model::activate(&database, "24h-kyoto", now)
            .await
            .is_err()
    );

    let alice = Player::record_seen(&database, "alice", "Alice").await?;
    let bob = Player::record_seen(&database, "bob", "Bob").await?;
    let xfg_id = zinc_event::load_vehicles(&database, &["24h-kyoto".to_owned()])
        .await?
        .remove("24h-kyoto")
        .unwrap()[0]
        .vehicle
        .id;

    // Alice: 2 laps (total 180s, best 89s on lap 2).
    // Bob: 2 laps (total 182s, best 88s on lap 1).
    let _ = event_lap::Model::record(&database, "24h-kyoto", alice.id, xfg_id, 91_000, now).await?;
    let _ = event_lap::Model::record(
        &database,
        "24h-kyoto",
        alice.id,
        xfg_id,
        89_000,
        now + time::Duration::seconds(90),
    )
    .await?;
    let _ = event_lap::Model::record(&database, "24h-kyoto", bob.id, xfg_id, 88_000, now).await?;
    let _ = event_lap::Model::record(
        &database,
        "24h-kyoto",
        bob.id,
        xfg_id,
        94_000,
        now + time::Duration::seconds(95),
    )
    .await?;

    let yellow = event_incident::Model::record(
        &database,
        NewEventIncident {
            event_id: "24h-kyoto".into(),
            player_id: alice.id,
            other_player_id: None,
            kind: IncidentKind::YellowFlag,
            occurred_at: now,
            closing_speed: None,
            detail: None,
        },
    )
    .await?;
    assert_eq!(yellow.kind, IncidentKind::YellowFlag);
    let contact = event_incident::Model::record(
        &database,
        NewEventIncident {
            event_id: "24h-kyoto".into(),
            player_id: alice.id,
            other_player_id: Some(bob.id),
            kind: IncidentKind::Collision,
            occurred_at: now + time::Duration::seconds(5),
            closing_speed: Some(4.5),
            detail: None,
        },
    )
    .await?;
    assert_eq!(contact.other_player_id, Some(bob.id));

    let standings = event_standings(&database, "24h-kyoto").await?;
    assert_eq!(standings.len(), 2);
    // Equal laps -> Alice wins on lower total elapsed time (180s < 182s).
    assert_eq!(standings[0].username, "alice");
    assert_eq!(standings[0].laps_done, 2);
    assert_eq!(
        standings[0].total_time_ms,
        Milliseconds::from_millis(180_000)
    );
    assert_eq!(standings[0].best_lap_ms, Milliseconds::from_millis(89_000));
    assert_eq!(standings[0].best_lap_number, 2);

    assert_eq!(standings[1].username, "bob");
    assert_eq!(standings[1].laps_done, 2);
    assert_eq!(
        standings[1].total_time_ms,
        Milliseconds::from_millis(182_000)
    );
    assert_eq!(standings[1].best_lap_ms, Milliseconds::from_millis(88_000));
    assert_eq!(standings[1].best_lap_number, 1);

    // Mark finished (stays active until manual !event end).
    let finished_standings = finish_event(&database, "24h-kyoto", now).await?;
    assert_eq!(finished_standings.len(), 2);
    let reloaded = zinc_event::Model::find_by_slug(&database, "24h-kyoto")
        .await?
        .unwrap();
    assert!(reloaded.finished_at.is_some());
    assert!(reloaded.active, "stays active until manual !event end");

    // Manual deactivation clears active flag; cannot reactivate a finished event.
    let _ = zinc_event::Model::deactivate(&database, "24h-kyoto").await?;
    assert!(zinc_event::Model::find_active(&database).await?.is_none());
    assert!(
        zinc_event::Model::activate(&database, "24h-kyoto", now)
            .await
            .is_err()
    );

    Ok(())
}
