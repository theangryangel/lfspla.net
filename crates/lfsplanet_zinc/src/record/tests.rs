use super::*;
use crate::standings;
use sea_orm::{ColumnTrait, QueryFilter, QueryOrder, SqlxPostgresConnector};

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
        vehicle: Vehicle::Xrg,
        grid_position: Some(2),
        status: EntryStatus::Finished,
        finish_position: Some(position),
        confirm: Some(RaceConfirmFlags::CONFIRMED),
        race_time: Some(Duration::from_millis(271_340)),
        best_lap: Some(Duration::from_millis(89_120)),
        best_lap_number: Some(2),
        laps_done: 3,
        pit_stops: 0,
        points,
    }
}

fn retired(uname: &str) -> EntryRecord {
    EntryRecord {
        status: EntryStatus::Dnf,
        finish_position: None,
        confirm: None,
        race_time: None,
        laps_done: 1,
        points: 0,
        ..finished(uname, 1, 0)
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

fn race(entries: Vec<EntryRecord>, incidents: Vec<IncidentRecord>) -> Record {
    Record::Race(RaceRecord {
        track: "BL1".parse().unwrap(),
        layout: Some("Club".into()),
        length: RaceLength::Laps(3),
        started_at: OffsetDateTime::now_utc(),
        ended_at: OffsetDateTime::now_utc(),
        entries,
        incidents,
    })
}

#[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
#[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
async fn a_race_is_written_whole(pool: sqlx::PgPool) -> anyhow::Result<()> {
    let database = database(pool).await?;
    let mut writer = Writer::new(database.clone());

    writer
        .apply(race(
            vec![finished("bob", 1, 1), retired("amy")],
            vec![
                incident("bob", IncidentKind::YellowFlag, None),
                // Cat was only on the other end of contact: still a player.
                incident("amy", IncidentKind::Collision, Some("cat")),
            ],
        ))
        .await?;
    // No incidents at all is fine too.
    writer
        .apply(race(
            vec![finished("amy", 1, 1), finished("bob", 2, 1)],
            vec![],
        ))
        .await?;

    let rounds = round::Entity::find()
        .order_by_asc(round::Column::Id)
        .all(&database)
        .await?;
    assert_eq!(rounds.len(), 2);
    assert_eq!(rounds[0].race_length(), Some(RaceLength::Laps(3)));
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

    // What ZINC loads at startup: only those who raced.
    let standings = standings::load(&database).await?;
    let (bob, amy) = (standings["bob"], standings["amy"]);
    assert_eq!((bob.points, bob.races, bob.wins, bob.yellows), (2, 2, 1, 1));
    assert_eq!(
        (amy.points, amy.races, amy.wins, amy.collisions),
        (1, 2, 1, 1)
    );
    assert!(!standings.contains_key("cat"));
    assert!(amy.order > bob.order, "bob was seen first");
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
        .apply(race(vec![finished("bob", 1, 1), unknown], vec![]))
        .await;
    assert!(failed.is_err());
    assert_eq!(round::Entity::find().all(&database).await?.len(), 0);
    assert_eq!(entry::Entity::find().all(&database).await?.len(), 0);
    Ok(())
}

#[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
#[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
async fn players_take_the_latest_name_seen(pool: sqlx::PgPool) -> anyhow::Result<()> {
    let database = database(pool).await?;
    let mut writer = Writer::new(database.clone());
    for pname in ["Bob", "^1B^7ob ^v^^"] {
        writer
            .apply(Record::Seen(DriverName {
                uname: "Bob".into(),
                pname: pname.into(),
            }))
            .await?;
    }
    let bob = Player::find_by_username(&database, "bob").await?.unwrap();
    // Colours stripped, escapes undone.
    assert_eq!(bob.display_name, "Bob |^");
    assert_eq!(bob.lfs_username, "Bob");
    assert_eq!(bob.last_authenticated_at, None);

    // Nothing but colours: the username stands in.
    writer
        .apply(Record::Seen(DriverName {
            uname: "Bob".into(),
            pname: "^1^7".into(),
        }))
        .await?;
    let bob = Player::find_by_username(&database, "bob").await?.unwrap();
    assert_eq!(bob.display_name, "Bob");
    Ok(())
}
