//! Read queries for the website: standings, races, drivers and fastest laps.
//!
//! Standings rank by points, then wins, then player id: the order ZINC uses in
//! game. Every race here had results; ZINC writes nothing else.

mod laps;
mod races;
mod standings;

use lfsplanet_core::models::Player;
use sea_orm::{ConnectionTrait, DbBackend, DbErr, FromQueryResult, Statement, Value};

pub use laps::{FastestLap, circuit_fastest_laps, fastest_laps};
pub use races::{
    DriverRace, IncidentCounts, RaceFilter, RaceResult, RaceSummary, race, race_incidents, races,
    results,
};
pub use standings::{
    NationStanding, Standing, TeamStanding, nation_standings, standings, team_standings,
};
pub(crate) use standings::{driver_totals, ranked_count, standings_page};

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

/// ZINC stats and history queries attached to a [`Player`].
#[allow(async_fn_in_trait)]
pub trait PlayerZincStats {
    async fn zinc_standing(
        &self,
        database: &impl ConnectionTrait,
    ) -> Result<Option<Standing>, DbErr>;

    async fn zinc_incident_counts(
        &self,
        database: &impl ConnectionTrait,
    ) -> Result<IncidentCounts, DbErr>;

    async fn zinc_recent_races(
        &self,
        database: &impl ConnectionTrait,
        limit: u64,
    ) -> Result<Vec<DriverRace>, DbErr>;
}

impl PlayerZincStats for Player {
    async fn zinc_standing(
        &self,
        database: &impl ConnectionTrait,
    ) -> Result<Option<Standing>, DbErr> {
        Standing::find_by_statement(Statement::from_sql_and_values(
            DbBackend::Postgres,
            format!(
                "{} SELECT * FROM ranked WHERE player_id = $1",
                standings::totals_cte()
            ),
            [self.id.into()],
        ))
        .one(database)
        .await
    }

    async fn zinc_incident_counts(
        &self,
        database: &impl ConnectionTrait,
    ) -> Result<IncidentCounts, DbErr> {
        Ok(
            IncidentCounts::find_by_statement(Statement::from_sql_and_values(
                DbBackend::Postgres,
                "SELECT COUNT(*) FILTER (WHERE kind = 'yellow_flag') AS yellow_flags,
                    COUNT(*) FILTER (WHERE kind = 'blue_flag') AS blue_flags,
                    COUNT(*) FILTER (WHERE kind = 'blue_flag_yield') AS blue_flag_yields,
                    COUNT(*) FILTER (WHERE kind = 'collision') AS collisions,
                    COUNT(*) FILTER (WHERE kind = 'object_hit') AS object_hits,
                    COUNT(*) FILTER (WHERE kind = 'penalty') AS penalties,
                    COUNT(*) FILTER (WHERE kind = 'teleport_to_pits') AS teleports_to_pits
             FROM zinc_incident WHERE player_id = $1",
                [self.id.into()],
            ))
            .one(database)
            .await?
            .unwrap_or_default(),
        )
    }

    async fn zinc_recent_races(
        &self,
        database: &impl ConnectionTrait,
        limit: u64,
    ) -> Result<Vec<DriverRace>, DbErr> {
        DriverRace::find_by_statement(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT r.id AS round_id, COALESCE(zt.name, t.name) AS circuit_name,
                    r.track_id, t.name AS track_name, r.layout, r.started_at,
                    e.vehicle_id, COALESCE(zv.name, v.name) AS vehicle_name, e.status, e.finish_position,
                    e.points, e.safety_delta,
                    (SELECT COUNT(*) FROM zinc_round_entry o WHERE o.round_id = r.id) AS drivers
             FROM zinc_round_entry e
             JOIN zinc_round r ON r.id = e.round_id
             JOIN track t ON t.id = r.track_id
             LEFT JOIN zinc_combo c ON c.id = r.combo_id
             LEFT JOIN zinc_track zt ON zt.id = c.zinc_track_id
             JOIN vehicle v ON v.id = e.vehicle_id
             LEFT JOIN zinc_vehicle zv ON zv.id = e.zinc_vehicle_id
             WHERE e.player_id = $1
             ORDER BY r.started_at DESC, r.id DESC
             LIMIT $2",
            [self.id.into(), limit_value(limit)],
        ))
        .all(database)
        .await
    }
}

#[cfg(test)]
mod tests;
