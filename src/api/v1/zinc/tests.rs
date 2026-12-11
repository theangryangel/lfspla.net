use std::time::Duration;

use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use insim_core::vehicle::Vehicle;
use lfsplanet_zinc::{
    models::EntryStatus,
    safety::SafetyMode,
    services::record::{DriverName, EntryRecord, RaceRecord, Writer},
};
use serde_json::{Value, json};
use time::OffsetDateTime;
use tower::ServiceExt;

use super::*;

async fn request(state: &ApiState, path: &str) -> (StatusCode, Value) {
    let response = crate::api::router(state.hotlaps.max_spr_upload_bytes())
        .with_state(state.clone())
        .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn ok(state: &ApiState, path: &str) -> Value {
    let (status, body) = request(state, path).await;
    assert_eq!(status, StatusCode::OK, "{path}: {body}");
    body
}

#[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
#[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
async fn events_expose_the_manual_schedule_and_details_for_one_server(
    pool: sqlx::PgPool,
) -> anyhow::Result<()> {
    sqlx::query(
        "INSERT INTO zinc_event (id, server_id, title, description, kind, status, scheduled_start_at, config)
         VALUES
         (1, 'default', 'Active event', 'Plain text <rules>', 'idle', 'active', '2030-01-01T18:00:00Z', '{\"private\":true}'),
         (2, 'default', 'Shortcut evening', 'Find your route.', 'shortcut', 'scheduled', '2027-01-01T18:00:00Z', '{}'),
         (3, 'default', 'Still scheduled', '', 'shortcut', 'scheduled', '2020-01-01T18:00:00Z', '{}'),
         (4, 'default', 'Paused event', '', 'idle', 'paused', '2027-01-02T18:00:00Z', '{}'),
         (5, 'default', 'Later event', '', 'precision', 'scheduled', '2027-01-03T18:00:00Z', '{}'),
         (6, 'default', 'Completed event', '', 'shortcut', 'completed', '2025-01-01T18:00:00Z', '{}'),
         (7, 'default', 'Cancelled event', '', 'shortcut', 'cancelled', '2024-01-01T18:00:00Z', '{}'),
         (8, 'other-server', 'Another server', '', 'idle', 'active', '2027-01-01T18:00:00Z', '{}')"
    ).execute(&pool).await?;
    let mut state = ApiState::for_tests(sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(
        pool,
    ));
    state.zinc_join_url = Some("lfs://join=Test%20Server".into());
    let upcoming = ok(&state, "/api/v1/zinc/events?per_page=2").await;
    assert_eq!(upcoming["pagination"]["total_items"], 5);
    assert_eq!(upcoming["items"][0]["id"], 1);
    assert_eq!(upcoming["items"][1]["id"], 3);
    let next = ok(&state, "/api/v1/zinc/events?per_page=2&page=2").await;
    assert_eq!(next["items"][0]["id"], 2);
    let past = ok(&state, "/api/v1/zinc/events?view=past").await;
    assert_eq!(past["pagination"]["total_items"], 2);
    assert_eq!(past["items"][0]["id"], 6);
    assert_eq!(past["items"][1]["id"], 7);
    let all = ok(&state, "/api/v1/zinc/events?view=all&kind=shortcut").await;
    assert_eq!(all["pagination"]["total_items"], 4);
    let detail = ok(&state, "/api/v1/zinc/events/1").await;
    assert_eq!(detail["event"]["description"], "Plain text <rules>");
    assert_eq!(detail["event"]["status"], "active");
    assert_eq!(
        detail["event"]["scheduled_start_at"],
        "2030-01-01T18:00:00Z"
    );
    assert_eq!(detail["event"]["scheduled_end_at"], Value::Null);
    assert_eq!(detail["join_url"], "lfs://join=Test%20Server");
    assert!(detail["event"].get("config").is_none());
    assert_eq!(
        request(&state, "/api/v1/zinc/events/8").await.0,
        StatusCode::NOT_FOUND
    );
    state.zinc_server_id = "other-server".into();
    assert_eq!(
        ok(&state, "/api/v1/zinc/events").await["pagination"]["total_items"],
        1
    );
    Ok(())
}

#[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
#[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
async fn event_results_are_ranked_paginated_and_scoped_to_the_server(
    pool: sqlx::PgPool,
) -> anyhow::Result<()> {
    use lfsplanet_core::models::player::Model as Player;
    use lfsplanet_zinc::{
        models::{
            event::{EventKind, EventStatus},
            event_result::EventResultData,
        },
        services::{event_results, events},
    };
    use sea_orm::{ActiveModelTrait, Set};
    let state = ApiState::for_tests(sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(
        pool,
    ));
    let a = Player::record_seen(&state.database, "results-a", "Alice")
        .await?
        .id;
    let b = Player::record_seen(&state.database, "results-b", "Bob")
        .await?
        .id;
    let data = EventResultData::Shortcut {
        vehicle: "XFG".into(),
        best_time_ms: 42_000,
        attempts: 3,
    };
    let slower = EventResultData::Shortcut {
        vehicle: "XFG".into(),
        best_time_ms: 43_000,
        attempts: 3,
    };
    let mut event: lfsplanet_zinc::models::event::ActiveModel =
        events::create_idle(&state.database, "default")
            .await?
            .into();
    event.kind = Set(EventKind::Shortcut);
    event.status = Set(EventStatus::Paused);
    let event = event.update(&state.database).await?;
    event_results::record(&state.database, event.id, a, data).await?;
    event_results::record(&state.database, event.id, b, slower.clone()).await?;
    let path = format!("/api/v1/zinc/events/{}/results", event.id);
    let result = ok(&state, &format!("{path}?per_page=1&page=2")).await;
    assert_eq!(result["pagination"]["total_items"], 2);
    assert_eq!(result["items"][0]["player"]["lfs_username"], "results-b");
    assert_eq!(result["items"][0]["position"], 2);
    assert_eq!(result["items"][0]["data"], serde_json::to_value(slower)?);
    let elsewhere = events::create_idle(&state.database, "other").await?;
    assert_eq!(
        request(
            &state,
            &format!("/api/v1/zinc/events/{}/results", elsewhere.id)
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    let idle = events::create_idle(&state.database, "default").await?;
    assert_eq!(
        ok(&state, &format!("/api/v1/zinc/events/{}/results", idle.id)).await["items"],
        json!([])
    );
    Ok(())
}

fn entry(uname: &str, position: Option<u8>, best_lap_ms: u64) -> EntryRecord {
    EntryRecord {
        driver: DriverName {
            uname: uname.into(),
            pname: format!("^7{uname}"),
        },
        vehicle: Vehicle::Xrg,
        zinc_vehicle_id: None,
        class: None,
        class_position: None,
        grid_position: Some(1),
        status: if position.is_some() {
            EntryStatus::Finished
        } else {
            EntryStatus::Dnf
        },
        finish_position: position,
        confirm: None,
        race_time: position.map(|p| Duration::from_millis(270_000 + u64::from(p) * 1000)),
        best_lap: Some(Duration::from_millis(best_lap_ms)),
        best_lap_number: Some(2),
        laps_done: 3,
        pit_stops: 0,
        points: u32::from(position.is_some()),
        safety_delta: if position.is_some() { 14 } else { -3 },
    }
}

async fn write_race(
    writer: &mut Writer,
    combo_id: Option<&str>,
    track: &str,
    layout: Option<&str>,
    laps: u16,
    entries: Vec<EntryRecord>,
) -> anyhow::Result<()> {
    writer
        .write_race(RaceRecord {
            upvotes: 0,
            downvotes: 0,
            combo_id: combo_id.map(str::to_owned),
            track: track.parse().unwrap(),
            layout: layout.map(str::to_owned),
            length: RaceLength::Laps(laps),
            safety_mode: SafetyMode::Standard,
            started_at: OffsetDateTime::now_utc(),
            ended_at: OffsetDateTime::now_utc(),
            entries,
            incidents: Vec::new(),
        })
        .await
}

async fn seeded(pool: sqlx::PgPool) -> anyhow::Result<ApiState> {
    let database = sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(pool);
    lfsplanet_core::catalogue::fixtures::tracks(&database).await?;
    lfsplanet_core::catalogue::fixtures::vehicles(&database).await?;
    let mut writer = Writer::new(database.clone());
    write_race(
        &mut writer,
        None,
        "BL1",
        None,
        3,
        vec![entry("bob", Some(1), 90_000), entry("amy", None, 89_000)],
    )
    .await?;
    write_race(
        &mut writer,
        None,
        "AS1",
        None,
        3,
        vec![entry("amy", Some(1), 60_000), entry("bob", Some(2), 61_000)],
    )
    .await?;
    sqlx::query("INSERT INTO player (lfs_username, display_name) VALUES ('new', 'New')")
        .execute(database.get_postgres_connection_pool())
        .await?;
    Ok(ApiState::for_tests(database))
}

#[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
#[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
async fn drivers_standings_and_races(pool: sqlx::PgPool) -> anyhow::Result<()> {
    let state = seeded(pool).await?;

    let bob = ok(&state, "/api/v1/players/bob/zinc").await;
    assert_eq!(bob["totals"]["position"], 1);
    assert_eq!(bob["totals"]["races"], 2);
    assert_eq!(bob["incidents"]["yellow_flags"], 0);
    let recent = bob["recent_races"].as_array().unwrap();
    assert_eq!(recent.len(), 2);
    assert_eq!(recent[0]["track"]["code"], "AS1");
    assert_eq!(recent[0]["finish_position"], 2);

    let new = ok(&state, "/api/v1/players/new/zinc").await;
    assert_eq!(new["totals"], Value::Null);
    assert_eq!(new["recent_races"], json!([]));
    assert_eq!(
        request(&state, "/api/v1/players/nobody/zinc").await.0,
        StatusCode::NOT_FOUND
    );

    let standings = ok(&state, "/api/v1/zinc/standings").await;
    assert_eq!(standings["pagination"]["total_items"], 2);
    assert_eq!(standings["items"][0]["player"]["lfs_username"], "bob");

    // Track filter is case-insensitive and validated even when player is unknown.
    let bl1_races = ok(&state, "/api/v1/zinc/races?track=bl1").await;
    assert_eq!(bl1_races["pagination"]["total_items"], 1);
    let race_id = bl1_races["items"][0]["id"].as_i64().unwrap();
    assert_eq!(bl1_races["items"][0]["upvotes"], 0);
    assert_eq!(bl1_races["items"][0]["downvotes"], 0);
    sqlx::query("UPDATE zinc_round SET upvotes = 3, downvotes = 1 WHERE id = $1")
        .bind(race_id)
        .execute(state.database.get_postgres_connection_pool())
        .await?;
    let detail = ok(&state, &format!("/api/v1/zinc/races/{race_id}")).await;
    assert_eq!(detail["race"]["id"], race_id);
    assert_eq!(detail["race"]["upvotes"], 3);
    assert_eq!(detail["race"]["downvotes"], 1);
    assert_eq!(detail["results"].as_array().unwrap().len(), 2);
    assert!(
        detail["report"]["summary"]
            .as_str()
            .is_some_and(|s| !s.is_empty())
    );

    assert_eq!(
        request(&state, "/api/v1/zinc/races?player=nobody&track=INVALID")
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    Ok(())
}

#[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
#[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
async fn combo_detail_vehicles_and_fastest_laps_track_variants(
    pool: sqlx::PgPool,
) -> anyhow::Result<()> {
    let database = sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(pool);
    lfsplanet_core::catalogue::fixtures::tracks(&database).await?;
    lfsplanet_core::catalogue::fixtures::vehicles(&database).await?;
    let pg = database.get_postgres_connection_pool();

    sqlx::query(
        "INSERT INTO zinc_vehicle_class (name, description, sort_order)
         VALUES ('TB3', 'Turbo 3', 10), ('TBO', 'Turbo Open', 20)",
    )
    .execute(pg)
    .await?;
    sqlx::query(
        "INSERT INTO zinc_vehicle (id, vehicle_id, name, class, points_required, h_mass, h_tres)
         VALUES ('fxo3', 'FXO', 'FXO3', 'TB3', 2, 0, 31),
                ('fxo',  'FXO', NULL,   'TBO', 4, 0, 0)",
    )
    .execute(pg)
    .await?;
    sqlx::query(
        "INSERT INTO zinc_track (id, track_id, name) VALUES ('bl1', 'BL1', 'Blackwood GP')",
    )
    .execute(pg)
    .await?;
    sqlx::query(
        "INSERT INTO zinc_combo (id, zinc_track_id, race_length_kind, race_length, enabled)
         VALUES ('bl1-fxo', 'bl1', 'laps', 5, TRUE)",
    )
    .execute(pg)
    .await?;
    sqlx::query(
        "INSERT INTO zinc_combo_vehicle (combo_id, zinc_vehicle_id)
         VALUES ('bl1-fxo', 'fxo3'), ('bl1-fxo', 'fxo')",
    )
    .execute(pg)
    .await?;

    let mut fxo3 = entry("amy", Some(1), 88_000);
    fxo3.vehicle = Vehicle::Fxo;
    fxo3.zinc_vehicle_id = Some("fxo3".into());
    fxo3.class = Some("TB3".into());

    let mut fxo = entry("bob", Some(2), 82_000);
    fxo.vehicle = Vehicle::Fxo;
    fxo.zinc_vehicle_id = Some("fxo".into());
    fxo.class = Some("TBO".into());

    let mut writer = Writer::new(database.clone());
    write_race(
        &mut writer,
        Some("bl1-fxo"),
        "BL1",
        None,
        5,
        vec![fxo3, fxo],
    )
    .await?;

    let state = ApiState::for_tests(database);

    // /api/v1/zinc/vehicles groups ladder entries by class in sort_order.
    let vehicles = ok(&state, "/api/v1/zinc/vehicles").await;
    let classes = vehicles["items"].as_array().unwrap();
    assert_eq!(classes.len(), 2);
    assert_eq!(classes[0]["name"], "TB3");
    assert_eq!(classes[0]["description"], "Turbo 3");
    assert_eq!(classes[1]["name"], "TBO");

    // /api/v1/zinc/combos includes the overall quickest lap for the combo.
    let combos = ok(&state, "/api/v1/zinc/combos").await;
    assert_eq!(combos["items"][0]["id"], "bl1-fxo");
    assert_eq!(combos["items"][0]["fastest_lap"]["zinc_vehicle_id"], "fxo");
    assert_eq!(combos["items"][0]["fastest_lap"]["best_lap_ms"], 82_000);

    // /api/v1/zinc/combos/{id} returns per-vehicle fastest laps.
    let detail = ok(&state, "/api/v1/zinc/combos/bl1-fxo").await;
    assert_eq!(detail["combo"]["id"], "bl1-fxo");
    let combo_laps = detail["fastest_laps"].as_array().unwrap();
    assert_eq!(combo_laps.len(), 2);
    assert_eq!(combo_laps[0]["zinc_vehicle_id"], "fxo");
    assert_eq!(
        (
            &combo_laps[1]["zinc_vehicle_id"],
            &combo_laps[1]["vehicle"]["name"]
        ),
        (&json!("fxo3"), &json!("FXO3"))
    );
    assert_eq!(
        request(&state, "/api/v1/zinc/combos/missing").await.0,
        StatusCode::NOT_FOUND
    );
    Ok(())
}
