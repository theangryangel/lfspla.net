//! Public era totals from a single database snapshot.
use super::Model;
use sea_orm::{ConnectionTrait, DbBackend, DbErr, FromQueryResult, Statement};

#[derive(Debug, FromQueryResult)]
pub struct EraStats {
    pub validated_hotlaps: i64,
    pub rankings: i64,
    pub charts: i64,
}

#[derive(Debug, FromQueryResult)]
pub struct MonthlyLapCount {
    pub month: String,
    pub validated_laps: i64,
}

impl Model {
    /// Current validated laps by submission month in UTC, including empty months
    /// between the first and last submission. Historical eras stop at their last lap.
    pub async fn monthly_lap_counts(
        &self,
        database: &impl ConnectionTrait,
    ) -> Result<Vec<MonthlyLapCount>, DbErr> {
        MonthlyLapCount::find_by_statement(Statement::from_sql_and_values(
            DbBackend::Postgres,
            r"
WITH counts AS (
    SELECT date_trunc('month', created_at AT TIME ZONE 'UTC') AS month,
        COUNT(*)::BIGINT AS validated_laps
    FROM hotlap WHERE era_id = $1 AND state = 'valid'
    GROUP BY month
), months AS (
    SELECT generate_series(MIN(month), MAX(month), INTERVAL '1 month') AS month FROM counts
)
SELECT to_char(months.month, 'YYYY-MM-DD') AS month,
    COALESCE(counts.validated_laps, 0)::BIGINT AS validated_laps
FROM months LEFT JOIN counts USING (month)
ORDER BY months.month
",
            [self.id.into()],
        ))
        .all(database)
        .await
    }

    pub async fn stats(&self, database: &impl ConnectionTrait) -> Result<EraStats, DbErr> {
        EraStats::find_by_statement(Statement::from_sql_and_values(
            DbBackend::Postgres,
            r"SELECT
                (SELECT COUNT(*) FROM hotlap WHERE era_id = $1 AND state = 'valid') AS validated_hotlaps,
                (SELECT COUNT(*) FROM ranking WHERE era_id = $1) AS rankings,
                (SELECT COUNT(*) FROM chart
                 WHERE era_id = $1 AND EXISTS (
                    SELECT 1 FROM ranking_chart_membership membership
                    WHERE membership.era_id = chart.era_id AND membership.chart_id = chart.id
                 )) AS charts",
            [self.id.into()],
        ))
        .one(database)
        .await?
        .ok_or_else(|| DbErr::RecordNotFound("era totals missing".into()))
    }
}
