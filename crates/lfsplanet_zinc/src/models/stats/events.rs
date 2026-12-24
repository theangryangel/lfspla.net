//! Aggregated leaderboard queries over `zinc_event_lap`.

use lfsplanet_core::milliseconds::Milliseconds;
use sea_orm::{ConnectionTrait, DbBackend, DbErr, FromQueryResult, Statement};

/// One driver's aggregated endurance standing across all stints in an event.
#[derive(Debug, Clone, PartialEq, Eq, FromQueryResult)]
pub struct EventStanding {
    pub player_id: i64,
    pub username: String,
    pub display_name: String,
    pub zinc_vehicle_id: i64,
    pub laps_done: i64,
    pub total_time_ms: Milliseconds,
    pub best_lap_ms: Milliseconds,
    pub best_lap_number: i64,
}

/// Standings for `event_id`: ordered by total laps descending, then total
/// elapsed lap time ascending, then best lap ascending.
///
/// Each driver's vehicle is the one they completed the most laps in (ties
/// broken by most recent lap).
pub async fn event_standings(
    database: &impl ConnectionTrait,
    event_id: &str,
) -> Result<Vec<EventStanding>, DbErr> {
    EventStanding::find_by_statement(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "WITH numbered AS (
             SELECT l.player_id,
                    l.zinc_vehicle_id,
                    l.lap_time_ms,
                    l.recorded_at,
                    l.id,
                    ROW_NUMBER() OVER (
                        PARTITION BY l.player_id
                        ORDER BY l.recorded_at ASC, l.id ASC
                    ) AS lap_number
             FROM zinc_event_lap l
             WHERE l.event_id = $1
         ),
         totals AS (
             SELECT player_id,
                    COUNT(*)::BIGINT AS laps_done,
                    SUM(lap_time_ms)::BIGINT AS total_time_ms,
                    MIN(lap_time_ms)::BIGINT AS best_lap_ms
             FROM numbered
             GROUP BY player_id
         ),
         best_laps AS (
             SELECT DISTINCT ON (player_id)
                    player_id,
                    lap_number AS best_lap_number
             FROM numbered
             ORDER BY player_id, lap_time_ms ASC, lap_number ASC
         ),
         top_vehicle AS (
             SELECT DISTINCT ON (player_id)
                    player_id,
                    zinc_vehicle_id
             FROM (
                 SELECT player_id,
                        zinc_vehicle_id,
                        COUNT(*) AS vehicle_laps,
                        MAX(recorded_at) AS last_used
                 FROM numbered
                 GROUP BY player_id, zinc_vehicle_id
             ) vc
             ORDER BY player_id, vehicle_laps DESC, last_used DESC
         )
         SELECT t.player_id,
                p.lfs_username AS username,
                p.display_name,
                tv.zinc_vehicle_id,
                t.laps_done,
                t.total_time_ms,
                t.best_lap_ms,
                bl.best_lap_number
         FROM totals t
         JOIN player p ON p.id = t.player_id
         JOIN best_laps bl ON bl.player_id = t.player_id
         JOIN top_vehicle tv ON tv.player_id = t.player_id
         ORDER BY t.laps_done DESC, t.total_time_ms ASC, t.best_lap_ms ASC, t.player_id ASC",
        [event_id.into()],
    ))
    .all(database)
    .await
}
