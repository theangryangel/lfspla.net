//! Team points use national scoring rules and current active team membership.
//! A player may contribute to each team they belong to. Records stay global:
//! membership never changes a chart's benchmark or points-paying positions.

use super::*;

/// Aggregated team result produced by the ranking calculation.
#[derive(Debug, Clone, PartialEq, FromQueryResult)]
pub struct TeamRankingRow {
    pub position: i64,
    pub team_id: i64,
    pub points: i64,
    pub handicap_ms: Milliseconds,
    pub contributing_laps: i64,
    pub contributing_charts: i64,
}

fn team_contributors_sql(rules: RankingRules) -> String {
    format!(
        r"
WITH eligible AS (
    SELECT
        ranking_chart_membership.chart_id,
        hotlap_personal_best.position AS chart_position,
        hotlap.player_id,
        hotlap.lap_time_ms
    FROM ranking_chart_membership
    JOIN hotlap_personal_best
      ON hotlap_personal_best.chart_id = ranking_chart_membership.chart_id
    JOIN hotlap ON hotlap.id = hotlap_personal_best.hotlap_id
    WHERE ranking_chart_membership.ranking_id = $1
),
records AS (
    SELECT chart_id, lap_time_ms AS record_ms
    FROM eligible
    WHERE chart_position = 1
),
scoring_laps AS (
    SELECT
        eligible.*,
        team_member.team_id,
        ROW_NUMBER() OVER (
            PARTITION BY chart_id, team_member.team_id
            ORDER BY chart_position, eligible.player_id
        ) AS team_position
    FROM eligible
    JOIN team_member ON team_member.player_id = eligible.player_id
    JOIN team ON team.id = team_member.team_id AND team.status = 'active'
    WHERE chart_position <= {nation_max_points}
),
contributors AS (
    SELECT
        scoring_laps.chart_id,
        scoring_laps.player_id,
        scoring_laps.team_id,
        scoring_laps.chart_position,
        scoring_laps.lap_time_ms,
        records.record_ms
    FROM scoring_laps
    JOIN records USING (chart_id)
    WHERE scoring_laps.team_position <= {nation_driver_limit}
)
",
        nation_max_points = rules.nation_max_points,
        nation_driver_limit = rules.nation_driver_limit
    )
}

impl Model {
    pub async fn teams(
        &self,
        database: &DatabaseConnection,
    ) -> Result<Vec<TeamRankingRow>, sea_orm::DbErr> {
        let rules = self.rules();
        // These values are constrained integer columns, so rendering them cannot
        // introduce SQL. Keeping the window limits literal is deliberate:
        // PostgreSQL can use bounded WindowAgg plans for this query.
        let sql = format!(
            r"
{contributors},
totals AS (
    SELECT
        team_id,
        SUM({nation_score_base} - chart_position)::BIGINT AS points,
        SUM(
            lap_time_ms - {benchmark}
        )::BIGINT AS handicap_ms,
        COUNT(*)::BIGINT AS contributing_laps,
        COUNT(DISTINCT chart_id)::BIGINT AS contributing_charts
    FROM contributors
    GROUP BY team_id
),
ranked AS (
    SELECT
        RANK() OVER (
            ORDER BY totals.points DESC, totals.handicap_ms
        )::BIGINT AS position,
        totals.team_id,
        totals.points,
        totals.handicap_ms,
        totals.contributing_laps,
        totals.contributing_charts
    FROM totals
)
SELECT *
FROM ranked
ORDER BY position, team_id
LIMIT $2
",
            contributors = team_contributors_sql(rules),
            benchmark = benchmark_sql("record_ms", rules.benchmark_percent),
            nation_score_base = rules.nation_max_points + 1,
        );

        TeamRankingRow::find_by_statement(Statement::from_sql_and_values(
            DbBackend::Postgres,
            sql,
            [self.id.into(), (STANDINGS_SIZE as i64).into()],
        ))
        .all(database)
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
    #[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
    async fn team_scores_use_global_positions_caps_and_current_active_rosters(
        pool: sqlx::PgPool,
    ) -> anyhow::Result<()> {
        sqlx::raw_sql(crate::test_support::FIXTURE_SQL)
            .execute(&pool)
            .await?;
        let database = sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(pool.clone());
        let original = crate::models::hotlap::Entity::find()
            .one(&database)
            .await?
            .unwrap();
        crate::models::Hotlap::validate_owned_for_testing(
            &database,
            original.id,
            original.player_id,
        )
        .await?;
        sqlx::query("UPDATE ranking SET nation_max_points = 5, nation_driver_limit = 2")
            .execute(&pool)
            .await?;
        // The world record belongs to an unaffiliated player. Team members have
        // global chart positions 2..7; position 6 and 7 must not score at all.
        let mut players = Vec::new();
        for index in 1..=6_i64 {
            let player: i64 = sqlx::query_scalar(
                "INSERT INTO player (lfs_username, display_name) VALUES ($1, $1) RETURNING id",
            )
            .bind(format!("team-driver-{index}"))
            .fetch_one(&pool)
            .await?;
            let hotlap: i64 = sqlx::query_scalar(
                r"
INSERT INTO hotlap (
    player_id, era_id, chart_id, track, vehicle, raw_vehicle_name, lap_time_ms,
    split_1_ms, split_2_ms, split_3_ms, split_4_ms, spr_attachment_id,
    source, fingerprint, steering, abs_enabled, player_flags, game_version, state
)
SELECT $1, era_id, chart_id, track, vehicle, raw_vehicle_name, $2,
       0, 0, 0, 0, spr_attachment_id, source, lpad($1::text, 64, '0'),
       steering, abs_enabled, player_flags, game_version, 'pending'
FROM hotlap WHERE id = $3 RETURNING id
",
            )
            .bind(player)
            .bind(60000 + 1000 * index)
            .bind(original.id)
            .fetch_one(&pool)
            .await?;
            crate::models::Hotlap::validate_owned_for_testing(&database, hotlap, player).await?;
            players.push(player);
        }
        let teams: Vec<i64> = sqlx::query_scalar("INSERT INTO team (name, status) VALUES ('A', 'active'), ('B', 'active'), ('C', 'active'), ('D', 'disbanded') RETURNING id")
            .fetch_all(&pool).await?;
        for player in &players {
            sqlx::query("INSERT INTO team_member (team_id, player_id) VALUES ($1, $2), ($3, $2)")
                .bind(teams[0])
                .bind(player)
                .bind(teams[3])
                .execute(&pool)
                .await?;
        }
        for team in [teams[1], teams[2]] {
            for player in [players[0], players[4]] {
                sqlx::query("INSERT INTO team_member (team_id, player_id) VALUES ($1, $2)")
                    .bind(team)
                    .bind(player)
                    .execute(&pool)
                    .await?;
            }
        }
        let ranking = Model::find(&database, original.era_id, "all")
            .await?
            .unwrap();
        let rows = ranking.teams(&database).await?;
        assert_eq!(rows.len(), 3); // Disbanded teams cannot score.
        assert_eq!(
            (rows[0].team_id, rows[0].points, rows[0].position),
            (teams[0], 7, 1)
        );
        assert_eq!(
            (rows[0].contributing_laps, rows[0].contributing_charts),
            (2, 1)
        );
        assert_eq!(rows[0].handicap_ms.as_millis(), -600);
        for row in &rows[1..] {
            assert_eq!((row.points, row.position, row.contributing_laps), (4, 2, 1));
            assert_eq!(row.handicap_ms.as_millis(), -800);
        }
        // Without a country, these same players cannot create national rows.
        assert!(ranking.nations(&database).await?.is_empty());
        sqlx::query("UPDATE ranking SET benchmark_percent = 107")
            .execute(&pool)
            .await?;
        let ranking = Model::find(&database, original.era_id, "all")
            .await?
            .unwrap();
        assert_eq!(
            ranking.teams(&database).await?[0].handicap_ms.as_millis(),
            -5400
        );
        // Membership changes apply immediately. B now has only a lap below the
        // points cutoff; C becomes disbanded. A's next two eligible laps score.
        sqlx::query("DELETE FROM team_member WHERE player_id = $1 AND team_id IN ($2, $3)")
            .bind(players[0])
            .bind(teams[0])
            .bind(teams[1])
            .execute(&pool)
            .await?;
        sqlx::query("UPDATE team SET status = 'disbanded' WHERE id = $1")
            .bind(teams[2])
            .execute(&pool)
            .await?;
        let rows = ranking.teams(&database).await?;
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].team_id, rows[0].points), (teams[0], 5));
        Ok(())
    }
}
