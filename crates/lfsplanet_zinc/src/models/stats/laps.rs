use lfsplanet_core::{milliseconds::Milliseconds, track_id::TrackId, vehicle_id::VehicleId};
use sea_orm::{
    ConnectionTrait, DbBackend, DbErr, FromQueryResult, Statement,
    prelude::TimeDateTimeWithTimeZone,
};

/// The fastest lap set on one track, layout and ZINC vehicle.
#[derive(Debug, Clone, FromQueryResult)]
pub struct FastestLap {
    pub track_id: TrackId,
    pub track_name: String,
    pub layout: Option<String>,
    pub zinc_vehicle_id: Option<String>,
    pub vehicle_id: VehicleId,
    pub vehicle_name: String,
    pub best_lap_ms: Milliseconds,
    pub player_id: i64,
    pub round_id: i64,
    pub set_at: TimeDateTimeWithTimeZone,
}

/// The fastest lap for each track, layout and ZINC vehicle (falling back to the
/// base vehicle when an entry wasn't matched to a ladder vehicle), optionally on
/// one track. A track with a layout is a different track, so a lap only compares
/// with others in the same vehicle on the same layout. Ties go to whoever set it
/// first.
pub async fn fastest_laps(
    database: &impl ConnectionTrait,
    track: Option<TrackId>,
) -> Result<Vec<FastestLap>, DbErr> {
    FastestLap::find_by_statement(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "SELECT * FROM (
             SELECT DISTINCT ON (r.track_id, r.layout, e.zinc_vehicle_id, e.vehicle_id)
                    r.track_id, t.name AS track_name, r.layout,
                    e.zinc_vehicle_id, e.vehicle_id,
                    COALESCE(zv.name, v.name) AS vehicle_name,
                    e.best_lap_ms, e.player_id, r.id AS round_id,
                    r.started_at AS set_at
             FROM zinc_round_entry e
             JOIN zinc_round r ON r.id = e.round_id
             JOIN track t ON t.id = r.track_id
             JOIN vehicle v ON v.id = e.vehicle_id
             LEFT JOIN zinc_vehicle zv ON zv.id = e.zinc_vehicle_id
             WHERE e.best_lap_ms IS NOT NULL AND ($1::TEXT IS NULL OR r.track_id = $1)
             ORDER BY r.track_id, r.layout, e.zinc_vehicle_id, e.vehicle_id, e.best_lap_ms, r.started_at, r.id
         ) laps
         ORDER BY track_id, layout NULLS FIRST, best_lap_ms",
        [track.map(|track| track.to_string()).into()],
    ))
    .all(database)
    .await
}

/// The fastest lap for each of `zinc_vehicle_ids` on one circuit (`track` +
/// optional `layout`), ordered fastest first.
pub async fn circuit_fastest_laps(
    database: &impl ConnectionTrait,
    track: TrackId,
    layout: Option<&str>,
    zinc_vehicle_ids: &[String],
) -> Result<Vec<FastestLap>, DbErr> {
    if zinc_vehicle_ids.is_empty() {
        return Ok(Vec::new());
    }
    FastestLap::find_by_statement(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "SELECT * FROM (
             SELECT DISTINCT ON (e.zinc_vehicle_id)
                    r.track_id, t.name AS track_name, r.layout,
                    e.zinc_vehicle_id, e.vehicle_id,
                    COALESCE(zv.name, v.name) AS vehicle_name,
                    e.best_lap_ms, e.player_id, r.id AS round_id,
                    r.started_at AS set_at
             FROM zinc_round_entry e
             JOIN zinc_round r ON r.id = e.round_id
             JOIN track t ON t.id = r.track_id
             JOIN vehicle v ON v.id = e.vehicle_id
             JOIN zinc_vehicle zv ON zv.id = e.zinc_vehicle_id
             WHERE e.best_lap_ms IS NOT NULL
               AND r.track_id = $1
               AND r.layout IS NOT DISTINCT FROM $2
               AND e.zinc_vehicle_id = ANY($3)
             ORDER BY e.zinc_vehicle_id, e.best_lap_ms, r.started_at, r.id
         ) laps
         ORDER BY best_lap_ms, set_at, round_id",
        [
            track.to_string().into(),
            layout.map(str::to_owned).into(),
            zinc_vehicle_ids.to_vec().into(),
        ],
    ))
    .all(database)
    .await
}
