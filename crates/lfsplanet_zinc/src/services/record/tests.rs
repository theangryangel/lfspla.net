use sea_orm::{ColumnTrait, QueryFilter, QueryOrder, SqlxPostgresConnector};

use super::*;
use crate::services::server::store::Store;

async fn database(pool: sqlx::PgPool) -> anyhow::Result<DatabaseConnection> {
    let database = SqlxPostgresConnector::from_sqlx_postgres_pool(pool);
    lfsplanet_core::catalogue::fixtures::tracks(&database).await?;
    lfsplanet_core::catalogue::fixtures::vehicles(&database).await?;
    Ok(database)
}

fn driver(uname: &str) -> DriverName {
    DriverName {
        uname: uname.into(),
        pname: format!("^7{uname}"),
    }
}

fn finished(uname: &str, position: u8, points: u32) -> EntryRecord {
    EntryRecord {
        driver: driver(uname),
        grid_position: Some(2),
        points,
        ..EntryRecord::test_record(uname, Some(position))
    }
}

fn retired(uname: &str) -> EntryRecord {
    EntryRecord {
        driver: driver(uname),
        grid_position: Some(2),
        ..EntryRecord::test_record(uname, None)
    }
}

fn incident(uname: &str, kind: IncidentKind, other: Option<&str>) -> IncidentRecord {
    IncidentRecord {
        driver: driver(uname),
        other: other.map(driver),
        kind,
        lap: Some(2),
        at: OffsetDateTime::now_utc(),
        closing_speed: other.map(|_| 4.5),
        detail: None,
    }
}

#[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
#[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
async fn a_race_is_written_whole(pool: sqlx::PgPool) -> anyhow::Result<()> {
    let database = database(pool).await?;
    let mut writer = Writer::new(database.clone());

    let mut race = RaceRecord::test_race(
        "BL1",
        Some("Club"),
        vec![finished("bob", 1, 1), retired("amy")],
        vec![
            incident("bob", IncidentKind::YellowFlag, None),
            // Cat was only on the other end of contact: still a player.
            incident("amy", IncidentKind::Collision, Some("cat")),
        ],
    );
    race.upvotes = 3;
    race.downvotes = 2;
    writer.write_race(race).await?;
    // No incidents at all is fine too.
    writer
        .write_race(RaceRecord::test_race(
            "BL1",
            Some("Club"),
            vec![finished("amy", 1, 1), finished("bob", 2, 1)],
            vec![],
        ))
        .await?;

    let rounds = round::Entity::find()
        .order_by_asc(round::Column::Id)
        .all(&database)
        .await?;
    assert_eq!(rounds.len(), 2);
    assert_eq!((rounds[0].upvotes, rounds[0].downvotes), (3, 2));
    assert_eq!((rounds[1].upvotes, rounds[1].downvotes), (0, 0));
    assert_eq!(
        RaceLength::from_columns(&rounds[0].race_length_kind, rounds[0].race_length),
        Some(RaceLength::Laps(3))
    );
    assert_eq!(rounds[0].layout.as_deref(), Some("Club"));

    let entries = entry::Entity::find()
        .filter(entry::Column::RoundId.eq(rounds[0].id))
        .all(&database)
        .await?;
    assert_eq!(entries.len(), 2);
    let bob = Player::find_by_username(&database, "bob").await?.unwrap();
    let bobs = entries.iter().find(|e| e.player_id == bob.id).unwrap();
    assert_eq!(bobs.status, EntryStatus::Finished);
    assert_eq!(bobs.finish_position, Some(1));
    assert_eq!(bobs.race_time_ms, Some(271_340));
    assert_eq!(
        (bobs.best_lap_ms, bobs.best_lap_number),
        (Some(89_120), Some(2))
    );
    assert_eq!(bobs.vehicle_id, VehicleId(Vehicle::Xrg));

    let incidents = incident::Entity::find().all(&database).await?;
    assert_eq!(incidents.len(), 2);
    let cat = Player::find_by_username(&database, "cat").await?.unwrap();
    assert!(incidents.iter().any(|i| i.other_player_id == Some(cat.id)));

    // On-demand reads for individual players and leaderboard pages.
    let store = Store::postgres(database.clone());
    let bob_driver = store.load_driver(&driver("bob")).await?;
    let amy_driver = store.load_driver(&driver("amy")).await?;
    assert_eq!(
        (bob_driver.points, bob_driver.yellows, bob_driver.collisions),
        (2, 1, 0)
    );
    assert_eq!(
        (amy_driver.points, amy_driver.yellows, amy_driver.collisions),
        (1, 0, 1)
    );
    let amy_me = store
        .load_top("amy", crate::services::server::store::TopTarget::Me, 1)
        .await?;
    assert_eq!((amy_me.page, amy_me.pages, amy_me.me_page), (1, 2, Some(1)));
    assert_eq!(amy_me.entries.len(), 1);
    assert_eq!(amy_me.entries[0].uname, "amy");

    let cat_me = store
        .load_top("cat", crate::services::server::store::TopTarget::Me, 8)
        .await?;
    assert_eq!((cat_me.page, cat_me.me_page), (0, None));

    let top = store
        .load_top("bob", crate::services::server::store::TopTarget::Page(0), 8)
        .await?;
    assert_eq!(top.entries.len(), 2);
    assert_eq!(top.me_page, Some(0));
    assert_eq!(top.entries[0].uname, "bob");
    assert_eq!(top.entries[1].uname, "amy");
    Ok(())
}

#[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
#[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
async fn a_race_that_fails_to_write_leaves_nothing(pool: sqlx::PgPool) -> anyhow::Result<()> {
    let database = database(pool).await?;
    let mut writer = Writer::new(database.clone());

    // A car the catalogue doesn't know breaks the entry's foreign key.
    let unknown = EntryRecord {
        vehicle: Vehicle::Mod(0xAB_CDEF),
        ..finished("amy", 2, 0)
    };
    let failed = writer
        .write_race(RaceRecord::test_race(
            "BL1",
            Some("Club"),
            vec![finished("bob", 1, 1), unknown],
            vec![],
        ))
        .await;
    assert!(failed.is_err());
    assert_eq!(round::Entity::find().all(&database).await?.len(), 0);
    assert_eq!(entry::Entity::find().all(&database).await?.len(), 0);
    Ok(())
}
