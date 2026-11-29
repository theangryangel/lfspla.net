use std::time::Duration;

use insim::{core::vehicle::Vehicle, insim::RaceConfirmFlags};
use lfsplanet_core::models::player::Model as Player;
use sea_orm::{DatabaseConnection, SqlxPostgresConnector};
use time::OffsetDateTime;

use super::*;
use crate::{
    models::incident::IncidentKind,
    race_length::RaceLength,
    record::{DriverName, EntryRecord, IncidentRecord, RaceRecord, Record, Writer},
};

fn entry(uname: &str, vehicle: Vehicle, position: Option<u8>, best_lap: u64) -> EntryRecord {
    EntryRecord {
        driver: DriverName {
            uname: uname.into(),
            pname: uname.into(),
        },
        vehicle,
        grid_position: None,
        status: if position.is_some() {
            EntryStatus::Finished
        } else {
            EntryStatus::Dnf
        },
        finish_position: position,
        confirm: position.map(|_| RaceConfirmFlags::CONFIRMED),
        race_time: position.map(|p| Duration::from_secs(270 + u64::from(p))),
        best_lap: Some(Duration::from_millis(best_lap)),
        best_lap_number: Some(2),
        laps_done: if position.is_some() { 3 } else { 1 },
        pit_stops: 0,
        points: u32::from(position.is_some()),
    }
}

/// Bob, amy and cat race twice on BL1 and once on AS1. Amy and bob tie on
/// points and wins; bob raced first, so ranks first.
async fn seeded(pool: sqlx::PgPool) -> anyhow::Result<DatabaseConnection> {
    let database = SqlxPostgresConnector::from_sqlx_postgres_pool(pool);
    lfsplanet_core::catalogue::fixtures::tracks(&database).await?;
    lfsplanet_core::catalogue::fixtures::vehicles(&database).await?;
    let mut writer = Writer::new(database.clone());
    let race = |track: &str, layout: Option<&str>, entries, incidents| {
        Record::Race(RaceRecord {
            track: track.parse().unwrap(),
            layout: layout.map(str::to_owned),
            length: RaceLength::Laps(3),
            started_at: OffsetDateTime::now_utc(),
            ended_at: OffsetDateTime::now_utc(),
            entries,
            incidents,
        })
    };
    writer
        .apply(race(
            "BL1",
            None,
            vec![
                entry("bob", Vehicle::Xrg, Some(1), 90_000),
                entry("amy", Vehicle::Xrg, Some(2), 89_500),
                entry("cat", Vehicle::Fxo, None, 85_000),
            ],
            vec![IncidentRecord {
                driver: DriverName {
                    uname: "cat".into(),
                    pname: "cat".into(),
                },
                other: None,
                kind: IncidentKind::YellowFlag,
                lap: Some(1),
                at: OffsetDateTime::now_utc(),
                closing_speed: None,
                detail: None,
            }],
        ))
        .await?;
    writer
        .apply(race(
            "BL1",
            Some("Club"),
            vec![
                entry("amy", Vehicle::Xrg, Some(1), 70_000),
                entry("bob", Vehicle::Xrg, Some(2), 71_000),
            ],
            vec![],
        ))
        .await?;
    writer
        .apply(race(
            "AS1",
            None,
            vec![entry("cat", Vehicle::Fxo, Some(1), 60_000)],
            vec![],
        ))
        .await?;
    Ok(database)
}

async fn id(database: &DatabaseConnection, uname: &str) -> i64 {
    Player::find_by_username(database, uname)
        .await
        .unwrap()
        .unwrap()
        .id
}

#[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
#[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
async fn standings_rank_by_points_then_wins_then_player(pool: sqlx::PgPool) -> anyhow::Result<()> {
    let database = seeded(pool).await?;
    let (bob, amy, cat) = (
        id(&database, "bob").await,
        id(&database, "amy").await,
        id(&database, "cat").await,
    );

    let (page, total) = standings(&database, 50, 0).await?;
    assert_eq!(total, 3);
    let order: Vec<_> = page
        .iter()
        .map(|s| (s.player_id, s.position, s.points, s.wins))
        .collect();
    assert_eq!(order, [(bob, 1, 2, 1), (amy, 2, 2, 1), (cat, 3, 1, 1)]);
    assert_eq!(page[2].races, 2);
    assert_eq!(page[0].podiums, 2);

    let (second, _) = standings(&database, 1, 1).await?;
    assert_eq!(second[0].player_id, amy);
    let cats = standing(&database, cat).await?.unwrap();
    assert_eq!((cats.position, cats.best_finish), (3, Some(1)));
    assert_eq!(incident_counts(&database, cat).await?.yellow_flags, 1);
    assert_eq!(incident_counts(&database, bob).await?.yellow_flags, 0);
    Ok(())
}

#[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
#[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
async fn races_list_newest_first_and_filter(pool: sqlx::PgPool) -> anyhow::Result<()> {
    let database = seeded(pool).await?;
    let cat = id(&database, "cat").await;

    let (all, total) = races(&database, &RaceFilter::default(), 50, 0).await?;
    assert_eq!(total, 3);
    assert_eq!(all[0].track_id.to_string(), "AS1");
    assert_eq!(all[0].winner_id, Some(cat));
    assert_eq!(all[2].drivers, 3);
    assert_eq!(all[2].race_length(), Some(RaceLength::Laps(3)));

    let on_bl1 = RaceFilter {
        track: Some("BL1".parse::<insim::core::track::Track>()?.into()),
        ..RaceFilter::default()
    };
    assert_eq!(races(&database, &on_bl1, 50, 0).await?.1, 2);
    let cats = RaceFilter {
        player_id: Some(cat),
        ..RaceFilter::default()
    };
    assert_eq!(races(&database, &cats, 50, 0).await?.1, 2);

    // Classified first, in order; then the rest.
    let first = all[2].id;
    let order: Vec<_> = results(&database, first)
        .await?
        .iter()
        .map(|r| (r.finish_position, r.status))
        .collect();
    assert_eq!(
        order,
        [
            (Some(1), EntryStatus::Finished),
            (Some(2), EntryStatus::Finished),
            (None, EntryStatus::Dnf),
        ]
    );
    assert!(race(&database, i64::MAX).await?.is_none());

    let recent = driver_races(&database, cat, 1).await?;
    assert_eq!(recent.len(), 1);
    assert_eq!(recent[0].track_id.to_string(), "AS1");
    Ok(())
}

#[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
#[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
async fn fastest_laps_are_per_track_layout_and_car(pool: sqlx::PgPool) -> anyhow::Result<()> {
    let database = seeded(pool).await?;
    let amy = id(&database, "amy").await;

    let bl1 = fastest_laps(
        &database,
        Some("BL1".parse::<insim::core::track::Track>()?.into()),
    )
    .await?;
    let laps: Vec<_> = bl1
        .iter()
        .map(|lap| {
            (
                lap.layout.clone(),
                lap.vehicle_id.to_string(),
                lap.best_lap_ms,
                lap.player_id,
            )
        })
        .collect();
    assert_eq!(
        laps,
        [
            // A retired driver's best lap still counts.
            (None, "FXO".to_owned(), 85_000, id(&database, "cat").await),
            (None, "XRG".to_owned(), 89_500, amy),
            (Some("Club".to_owned()), "XRG".to_owned(), 70_000, amy),
        ]
    );
    assert_eq!(fastest_laps(&database, None).await?.len(), 4);
    Ok(())
}
