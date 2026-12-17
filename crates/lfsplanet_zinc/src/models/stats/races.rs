use lfsplanet_core::{milliseconds::Milliseconds, track_id::TrackId, vehicle_id::VehicleId};
use sea_orm::{
    ColumnTrait, ConnectionTrait, DbBackend, DbErr, EntityTrait, FromQueryResult, QueryFilter,
    QueryOrder, Statement, prelude::TimeDateTimeWithTimeZone,
};

use super::{count, limit_value};
use crate::{
    models::{entry::EntryStatus, incident},
    race_length::RaceLength,
    safety::SafetyMode,
};

/// How often a driver's races have had each kind of incident.
#[derive(Debug, Clone, Default, FromQueryResult, serde::Serialize, utoipa::ToSchema)]
#[schema(as = ZincIncidentCounts)]
pub struct IncidentCounts {
    pub yellow_flags: i64,
    pub blue_flags: i64,
    pub blue_flag_yields: i64,
    pub collisions: i64,
    pub object_hits: i64,
    pub penalties: i64,
    pub teleports_to_pits: i64,
}

/// A race, as listed.
#[derive(Debug, Clone, FromQueryResult)]
pub struct RaceSummary {
    pub upvotes: i32,
    pub downvotes: i32,
    pub id: i64,
    pub combo_id: Option<String>,
    /// Seeded `zinc_track.id` when the race ran under a combo, if any.
    pub circuit_id: Option<String>,
    /// Curated circuit name (`zinc_track.name` if set, otherwise the base track's name).
    pub circuit_name: String,
    /// Layout/circuit author attribution from `zinc_track.author`, if set.
    pub circuit_author: Option<String>,
    pub track_id: TrackId,
    pub track_name: String,
    pub layout: Option<String>,
    pub race_length_kind: String,
    pub race_length: Option<i32>,
    pub safety_mode: SafetyMode,
    pub replay_attachment_id: Option<i64>,
    pub started_at: TimeDateTimeWithTimeZone,
    pub ended_at: TimeDateTimeWithTimeZone,
    pub drivers: i64,
    pub winner_id: Option<i64>,
    pub winner_vehicle_id: Option<VehicleId>,
    pub winner_vehicle_name: Option<String>,
}

impl RaceSummary {
    pub fn race_length(&self) -> Option<RaceLength> {
        RaceLength::from_columns(&self.race_length_kind, self.race_length)
    }
}

// Limit the winner join to one entry even when stored results contain tied
// first places. Match the player-id tie break used by the race detail results.
const RACES: &str = "
SELECT r.id, r.upvotes, r.downvotes, r.combo_id, zt.id AS circuit_id, COALESCE(zt.name, t.name) AS circuit_name,
       zt.author AS circuit_author,
       r.track_id, t.name AS track_name, r.layout, r.race_length_kind,
       r.race_length, r.safety_mode, r.replay_attachment_id, r.started_at, r.ended_at,
       (SELECT COUNT(*) FROM zinc_round_entry e WHERE e.round_id = r.id) AS drivers,
       w.player_id AS winner_id, w.vehicle_id AS winner_vehicle_id,
       COALESCE(wzv.name, wv.name) AS winner_vehicle_name
FROM zinc_round r
JOIN track t ON t.id = r.track_id
LEFT JOIN zinc_combo c ON c.id = r.combo_id
LEFT JOIN zinc_track zt ON zt.id = c.zinc_track_id
LEFT JOIN LATERAL (
    SELECT e.player_id, e.vehicle_id, e.zinc_vehicle_id
    FROM zinc_round_entry e
    WHERE e.round_id = r.id AND e.finish_position = 1
    ORDER BY e.player_id ASC
    LIMIT 1
) w ON TRUE
LEFT JOIN vehicle wv ON wv.id = w.vehicle_id
LEFT JOIN zinc_vehicle wzv ON wzv.id = w.zinc_vehicle_id";

/// Which races to list.
#[derive(Debug, Clone, Default)]
pub struct RaceFilter {
    pub track: Option<TrackId>,
    /// Only races this player drove in.
    pub player_id: Option<i64>,
}

/// One page of races, newest first, and how many match in all.
pub async fn races(
    database: &impl ConnectionTrait,
    filter: &RaceFilter,
    limit: u64,
    offset: u64,
) -> Result<(Vec<RaceSummary>, u64), DbErr> {
    let condition = "($1::TEXT IS NULL OR r.track_id = $1)
        AND ($2::BIGINT IS NULL OR EXISTS (
            SELECT 1 FROM zinc_round_entry pe WHERE pe.round_id = r.id AND pe.player_id = $2))";
    let track = filter.track.map(|t| t.to_string());
    let rows = RaceSummary::find_by_statement(Statement::from_sql_and_values(
        DbBackend::Postgres,
        format!(
            "{RACES} WHERE {condition} ORDER BY r.started_at DESC, r.id DESC LIMIT $3 OFFSET $4"
        ),
        [
            track.clone().into(),
            filter.player_id.into(),
            limit_value(limit),
            limit_value(offset),
        ],
    ))
    .all(database)
    .await?;
    let total = count(
        database,
        &format!("SELECT COUNT(*) AS count FROM zinc_round r WHERE {condition}"),
        [track.into(), filter.player_id.into()],
    )
    .await?;
    Ok((rows, total))
}

/// One race, if it exists.
pub async fn race(database: &impl ConnectionTrait, id: i64) -> Result<Option<RaceSummary>, DbErr> {
    RaceSummary::find_by_statement(Statement::from_sql_and_values(
        DbBackend::Postgres,
        format!("{RACES} WHERE r.id = $1"),
        [id.into()],
    ))
    .one(database)
    .await
}

/// One driver's result in a race.
#[derive(Debug, Clone, FromQueryResult)]
pub struct RaceResult {
    pub player_id: i64,
    pub vehicle_id: VehicleId,
    pub vehicle_name: String,
    pub zinc_vehicle_id: Option<String>,
    pub class: Option<String>,
    pub class_position: Option<i16>,
    pub grid_position: Option<i16>,
    pub status: EntryStatus,
    pub finish_position: Option<i16>,
    pub race_time_ms: Option<Milliseconds>,
    pub best_lap_ms: Option<Milliseconds>,
    pub best_lap_number: Option<i16>,
    pub laps_done: i32,
    pub pit_stops: i32,
    pub points: i32,
    pub safety_delta: i16,
    pub safety_after: i16,
}

/// A race's results: classified drivers in order, then the rest by laps done.
pub async fn results(
    database: &impl ConnectionTrait,
    round_id: i64,
) -> Result<Vec<RaceResult>, DbErr> {
    RaceResult::find_by_statement(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "SELECT e.player_id, e.vehicle_id, COALESCE(zv.name, v.name) AS vehicle_name,
                e.zinc_vehicle_id, e.class, e.class_position, e.grid_position, e.status,
                e.finish_position, e.race_time_ms, e.best_lap_ms, e.best_lap_number,
                e.laps_done, e.pit_stops, e.points, e.safety_delta, e.safety_after
         FROM zinc_round_entry e
         JOIN vehicle v ON v.id = e.vehicle_id
         LEFT JOIN zinc_vehicle zv ON zv.id = e.zinc_vehicle_id
         WHERE e.round_id = $1
         ORDER BY e.finish_position ASC NULLS LAST, e.laps_done DESC, e.player_id ASC",
        [round_id.into()],
    ))
    .all(database)
    .await
}

/// All recorded incidents for a race, in chronological order.
pub async fn race_incidents(
    database: &impl ConnectionTrait,
    round_id: i64,
) -> Result<Vec<incident::Model>, DbErr> {
    incident::Entity::find()
        .filter(incident::Column::RoundId.eq(round_id))
        .order_by_asc(incident::Column::OccurredAt)
        .order_by_asc(incident::Column::Id)
        .all(database)
        .await
}

/// A driver's race, for their recent races.
#[derive(Debug, Clone, FromQueryResult)]
pub struct DriverRace {
    pub round_id: i64,
    pub circuit_name: String,
    pub track_id: TrackId,
    pub track_name: String,
    pub layout: Option<String>,
    pub started_at: TimeDateTimeWithTimeZone,
    pub vehicle_id: VehicleId,
    pub vehicle_name: String,
    pub status: EntryStatus,
    pub finish_position: Option<i16>,
    pub points: i32,
    pub safety_delta: i16,
    pub drivers: i64,
}
