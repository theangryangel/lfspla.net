//! Read queries for the website: standings, races, drivers and fastest laps.
//!
//! Standings rank by points, then wins, then player id: the order ZINC uses in
//! game. Every race here had results; ZINC writes nothing else.

use lfsplanet_core::{track_id::TrackId, vehicle_id::VehicleId};
use sea_orm::{
    ConnectionTrait, DbBackend, DbErr, FromQueryResult, Statement, Value,
    prelude::TimeDateTimeWithTimeZone,
};

use crate::models::entry::EntryStatus;

/// Each driver's totals and position. Shared by standings and driver pages.
const TOTALS: &str = "
WITH totals AS (
    SELECT player_id,
           SUM(points)::BIGINT AS points,
           COUNT(*) AS races,
           COUNT(*) FILTER (WHERE finish_position = 1) AS wins,
           COUNT(*) FILTER (WHERE finish_position <= 3) AS podiums,
           MIN(finish_position) AS best_finish
    FROM zinc_round_entry
    GROUP BY player_id
), ranked AS (
    SELECT totals.*,
           ROW_NUMBER() OVER (ORDER BY points DESC, wins DESC, player_id) AS position
    FROM totals
)";

/// A driver's place in the standings.
#[derive(Debug, Clone, FromQueryResult)]
pub struct Standing {
    pub player_id: i64,
    pub position: i64,
    pub points: i64,
    pub races: i64,
    pub wins: i64,
    pub podiums: i64,
    pub best_finish: Option<i16>,
}

/// One page of the standings, and how many drivers there are in all.
pub async fn standings(
    database: &impl ConnectionTrait,
    limit: u64,
    offset: u64,
) -> Result<(Vec<Standing>, u64), DbErr> {
    let rows = Standing::find_by_statement(Statement::from_sql_and_values(
        DbBackend::Postgres,
        format!("{TOTALS} SELECT * FROM ranked ORDER BY position LIMIT $1 OFFSET $2"),
        [limit_value(limit), limit_value(offset)],
    ))
    .all(database)
    .await?;
    let total = count(
        database,
        "SELECT COUNT(DISTINCT player_id) AS count FROM zinc_round_entry",
        [],
    )
    .await?;
    Ok((rows, total))
}

/// A driver's standing, if they've raced.
pub async fn standing(
    database: &impl ConnectionTrait,
    player_id: i64,
) -> Result<Option<Standing>, DbErr> {
    Standing::find_by_statement(Statement::from_sql_and_values(
        DbBackend::Postgres,
        format!("{TOTALS} SELECT * FROM ranked WHERE player_id = $1"),
        [player_id.into()],
    ))
    .one(database)
    .await
}

/// How often a driver's races have had each kind of incident.
#[derive(Debug, Clone, Default, FromQueryResult)]
pub struct IncidentCounts {
    pub yellow_flags: i64,
    pub blue_flags: i64,
    pub collisions: i64,
    pub object_hits: i64,
    pub penalties: i64,
    pub teleports_to_pits: i64,
}

pub async fn incident_counts(
    database: &impl ConnectionTrait,
    player_id: i64,
) -> Result<IncidentCounts, DbErr> {
    Ok(
        IncidentCounts::find_by_statement(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT COUNT(*) FILTER (WHERE kind = 'yellow_flag') AS yellow_flags,
                COUNT(*) FILTER (WHERE kind = 'blue_flag') AS blue_flags,
                COUNT(*) FILTER (WHERE kind = 'collision') AS collisions,
                COUNT(*) FILTER (WHERE kind = 'object_hit') AS object_hits,
                COUNT(*) FILTER (WHERE kind = 'penalty') AS penalties,
                COUNT(*) FILTER (WHERE kind = 'teleport_to_pits') AS teleports_to_pits
         FROM zinc_incident WHERE player_id = $1",
            [player_id.into()],
        ))
        .one(database)
        .await?
        .unwrap_or_default(),
    )
}

/// A race, as listed.
#[derive(Debug, Clone, FromQueryResult)]
pub struct RaceSummary {
    pub id: i64,
    pub track_id: TrackId,
    pub track_name: String,
    pub layout: Option<String>,
    pub race_length_kind: String,
    pub race_length: Option<i32>,
    pub started_at: TimeDateTimeWithTimeZone,
    pub ended_at: TimeDateTimeWithTimeZone,
    pub drivers: i64,
    pub winner_id: Option<i64>,
    pub winner_vehicle_id: Option<VehicleId>,
    pub winner_vehicle_name: Option<String>,
}

impl RaceSummary {
    pub fn race_length(&self) -> Option<crate::race_length::RaceLength> {
        crate::race_length::RaceLength::from_columns(&self.race_length_kind, self.race_length)
    }
}

const RACES: &str = "
SELECT r.id, r.track_id, t.name AS track_name, r.layout, r.race_length_kind,
       r.race_length, r.started_at, r.ended_at,
       (SELECT COUNT(*) FROM zinc_round_entry e WHERE e.round_id = r.id) AS drivers,
       w.player_id AS winner_id, w.vehicle_id AS winner_vehicle_id,
       wv.name AS winner_vehicle_name
FROM zinc_round r
JOIN track t ON t.id = r.track_id
LEFT JOIN zinc_round_entry w ON w.round_id = r.id AND w.finish_position = 1
LEFT JOIN vehicle wv ON wv.id = w.vehicle_id";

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
    let filters = || -> [Value; 2] {
        [
            filter.track.map(|track| track.to_string()).into(),
            filter.player_id.into(),
        ]
    };
    let [track, player] = filters();
    let rows = RaceSummary::find_by_statement(Statement::from_sql_and_values(
        DbBackend::Postgres,
        format!(
            "{RACES} WHERE {condition} ORDER BY r.started_at DESC, r.id DESC LIMIT $3 OFFSET $4"
        ),
        [track, player, limit_value(limit), limit_value(offset)],
    ))
    .all(database)
    .await?;
    let total = count(
        database,
        &format!("SELECT COUNT(*) AS count FROM zinc_round r WHERE {condition}"),
        filters(),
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
    pub grid_position: Option<i16>,
    pub status: EntryStatus,
    pub finish_position: Option<i16>,
    pub race_time_ms: Option<i64>,
    pub best_lap_ms: Option<i64>,
    pub best_lap_number: Option<i16>,
    pub laps_done: i32,
    pub pit_stops: i32,
    pub points: i32,
}

/// A race's results: classified drivers in order, then the rest by laps done.
pub async fn results(
    database: &impl ConnectionTrait,
    round_id: i64,
) -> Result<Vec<RaceResult>, DbErr> {
    RaceResult::find_by_statement(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "SELECT e.player_id, e.vehicle_id, v.name AS vehicle_name, e.grid_position, e.status,
                e.finish_position, e.race_time_ms, e.best_lap_ms, e.best_lap_number,
                e.laps_done, e.pit_stops, e.points
         FROM zinc_round_entry e
         JOIN vehicle v ON v.id = e.vehicle_id
         WHERE e.round_id = $1
         ORDER BY e.finish_position NULLS LAST, e.laps_done DESC, e.player_id",
        [round_id.into()],
    ))
    .all(database)
    .await
}

/// A driver's race, for their recent races.
#[derive(Debug, Clone, FromQueryResult)]
pub struct DriverRace {
    pub round_id: i64,
    pub track_id: TrackId,
    pub track_name: String,
    pub layout: Option<String>,
    pub started_at: TimeDateTimeWithTimeZone,
    pub vehicle_id: VehicleId,
    pub vehicle_name: String,
    pub status: EntryStatus,
    pub finish_position: Option<i16>,
    pub points: i32,
    pub drivers: i64,
}

/// A driver's latest races, newest first.
pub async fn driver_races(
    database: &impl ConnectionTrait,
    player_id: i64,
    limit: u64,
) -> Result<Vec<DriverRace>, DbErr> {
    DriverRace::find_by_statement(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "SELECT r.id AS round_id, r.track_id, t.name AS track_name, r.layout, r.started_at,
                e.vehicle_id, v.name AS vehicle_name, e.status, e.finish_position, e.points,
                (SELECT COUNT(*) FROM zinc_round_entry o WHERE o.round_id = r.id) AS drivers
         FROM zinc_round_entry e
         JOIN zinc_round r ON r.id = e.round_id
         JOIN track t ON t.id = r.track_id
         JOIN vehicle v ON v.id = e.vehicle_id
         WHERE e.player_id = $1
         ORDER BY r.started_at DESC, r.id DESC
         LIMIT $2",
        [player_id.into(), limit_value(limit)],
    ))
    .all(database)
    .await
}

/// The fastest lap set on one track, layout and car.
#[derive(Debug, Clone, FromQueryResult)]
pub struct FastestLap {
    pub track_id: TrackId,
    pub track_name: String,
    pub layout: Option<String>,
    pub vehicle_id: VehicleId,
    pub vehicle_name: String,
    pub best_lap_ms: i64,
    pub player_id: i64,
    pub round_id: i64,
    pub set_at: TimeDateTimeWithTimeZone,
}

/// The fastest lap for each track, layout and car, optionally on one track.
/// A lap only compares with others in the same car on the same layout. Ties
/// go to whoever set it first.
pub async fn fastest_laps(
    database: &impl ConnectionTrait,
    track: Option<TrackId>,
) -> Result<Vec<FastestLap>, DbErr> {
    FastestLap::find_by_statement(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "SELECT * FROM (
             SELECT DISTINCT ON (r.track_id, r.layout, e.vehicle_id)
                    r.track_id, t.name AS track_name, r.layout, e.vehicle_id,
                    v.name AS vehicle_name, e.best_lap_ms, e.player_id, r.id AS round_id,
                    r.started_at AS set_at
             FROM zinc_round_entry e
             JOIN zinc_round r ON r.id = e.round_id
             JOIN track t ON t.id = r.track_id
             JOIN vehicle v ON v.id = e.vehicle_id
             WHERE e.best_lap_ms IS NOT NULL AND ($1::TEXT IS NULL OR r.track_id = $1)
             ORDER BY r.track_id, r.layout, e.vehicle_id, e.best_lap_ms, r.started_at, r.id
         ) laps
         ORDER BY track_id, layout NULLS FIRST, best_lap_ms",
        [track.map(|track| track.to_string()).into()],
    ))
    .all(database)
    .await
}

#[derive(FromQueryResult)]
struct Count {
    count: i64,
}

async fn count(
    database: &impl ConnectionTrait,
    sql: &str,
    values: impl IntoIterator<Item = Value>,
) -> Result<u64, DbErr> {
    let count = Count::find_by_statement(Statement::from_sql_and_values(
        DbBackend::Postgres,
        sql,
        values,
    ))
    .one(database)
    .await?
    .map_or(0, |row| row.count);
    Ok(u64::try_from(count).unwrap_or_default())
}

/// Pagination values are validated by the caller to fit a BIGINT.
fn limit_value(value: u64) -> Value {
    i64::try_from(value).unwrap_or(i64::MAX).into()
}

#[cfg(test)]
mod tests;
