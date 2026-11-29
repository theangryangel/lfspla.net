use super::*;
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use insim_core::vehicle::Vehicle;
use lfsplanet_zinc::record::{DriverName, EntryRecord, RaceRecord, Record, Writer};
use serde_json::{Value, json};
use std::time::Duration;
use tower::ServiceExt;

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

fn entry(uname: &str, position: Option<u8>, best_lap_ms: u64) -> EntryRecord {
    EntryRecord {
        driver: DriverName {
            uname: uname.into(),
            pname: format!("^7{uname}"),
        },
        vehicle: Vehicle::Xrg,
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
    }
}

async fn seeded(pool: sqlx::PgPool) -> anyhow::Result<ApiState> {
    let database = sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(pool);
    lfsplanet_core::catalogue::fixtures::tracks(&database).await?;
    lfsplanet_core::catalogue::fixtures::vehicles(&database).await?;
    let mut writer = Writer::new(database.clone());
    for (track, entries) in [
        (
            "BL1",
            vec![entry("bob", Some(1), 90_000), entry("amy", None, 89_000)],
        ),
        (
            "AS1",
            vec![entry("amy", Some(1), 60_000), entry("bob", Some(2), 61_000)],
        ),
    ] {
        writer
            .apply(Record::Race(RaceRecord {
                track: track.parse().unwrap(),
                layout: None,
                length: RaceLength::Laps(3),
                started_at: OffsetDateTime::now_utc(),
                ended_at: OffsetDateTime::now_utc(),
                entries,
                incidents: Vec::new(),
            }))
            .await?;
    }
    sqlx::query("INSERT INTO player (lfs_username, display_name) VALUES ('new', 'New')")
        .execute(database.get_postgres_connection_pool())
        .await?;
    Ok(ApiState::for_tests(database))
}

#[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
#[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
async fn standings_and_races(pool: sqlx::PgPool) -> anyhow::Result<()> {
    let state = seeded(pool).await?;

    let standings = ok(&state, "/api/v1/zinc/standings").await;
    assert_eq!(standings["pagination"]["total_items"], 2);
    let first = &standings["items"][0];
    assert_eq!(first["player"]["lfs_username"], "bob");
    assert_eq!(
        (
            &first["position"],
            &first["points"],
            &first["wins"],
            &first["podiums"]
        ),
        (&json!(1), &json!(2), &json!(1), &json!(2))
    );
    assert_eq!(standings["items"][1]["best_finish"], 1);

    let races = ok(&state, "/api/v1/zinc/races").await;
    assert_eq!(races["pagination"]["total_items"], 2);
    let latest = &races["items"][0];
    assert_eq!(
        latest["track"],
        json!({ "code": "AS1", "name": latest["track"]["name"] })
    );
    assert_eq!(latest["length"], json!({ "kind": "laps", "count": 3 }));
    assert_eq!(latest["winner"]["player"]["lfs_username"], "amy");
    assert_eq!(latest["winner"]["vehicle"]["code"], "XRG");
    assert_eq!(latest["drivers"], 2);

    let filtered = ok(&state, "/api/v1/zinc/races?track=BL1&player=BOB").await;
    assert_eq!(filtered["pagination"]["total_items"], 1);
    let nobody = ok(&state, "/api/v1/zinc/races?player=nobody").await;
    assert_eq!(nobody["items"], json!([]));
    let (status, body) = request(&state, "/api/v1/zinc/races?track=nope").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "invalid_track");

    let id = filtered["items"][0]["id"].as_i64().unwrap();
    let race = ok(&state, &format!("/api/v1/zinc/races/{id}")).await;
    let results = race["results"].as_array().unwrap();
    assert_eq!(results[0]["player"]["lfs_username"], "bob");
    assert_eq!(results[0]["status"], "finished");
    assert_eq!(results[1]["status"], "dnf");
    assert_eq!(results[1]["finish_position"], Value::Null);
    assert_eq!(results[1]["best_lap_ms"], 89_000);
    let (status, _) = request(&state, "/api/v1/zinc/races/999999").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    Ok(())
}

#[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
#[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
async fn fastest_laps_and_drivers(pool: sqlx::PgPool) -> anyhow::Result<()> {
    let state = seeded(pool).await?;

    let laps = ok(&state, "/api/v1/zinc/fastest-laps?track=BL1").await;
    assert_eq!(laps["items"].as_array().unwrap().len(), 1);
    // The retired driver's lap was still the fastest.
    assert_eq!(laps["items"][0]["player"]["lfs_username"], "amy");
    assert_eq!(laps["items"][0]["best_lap_ms"], 89_000);
    assert_eq!(
        ok(&state, "/api/v1/zinc/fastest-laps").await["items"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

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
    let (status, _) = request(&state, "/api/v1/players/nobody/zinc").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    Ok(())
}
