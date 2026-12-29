use lfsplanet_core::country::CountryCode;
use sea_orm::{ConnectionTrait, DbBackend, DbErr, FromQueryResult, Statement};

use super::{count, limit_value};
use crate::safety::SAFETY_NEUTRAL;

/// Each driver's totals and position. Shared by driver, nation, team, and
/// in-game standings queries.
pub(super) fn totals_cte() -> String {
    format!(
        "WITH latest_safety AS (
             SELECT DISTINCT ON (player_id) player_id, safety_after
             FROM zinc_round_entry
             ORDER BY player_id, round_id DESC
         ), totals AS (
             SELECT e.player_id,
                    SUM(e.points)::BIGINT AS points,
                    COUNT(*) AS races,
                    COUNT(*) FILTER (WHERE e.finish_position = 1) AS wins,
                    COUNT(*) FILTER (WHERE e.finish_position <= 3) AS podiums,
                    MIN(e.finish_position) AS best_finish,
                    COALESCE(ls.safety_after, {SAFETY_NEUTRAL})::SMALLINT AS safety_rating
             FROM zinc_round_entry e
             LEFT JOIN latest_safety ls ON ls.player_id = e.player_id
             GROUP BY e.player_id, ls.safety_after
         ), ranked AS (
             SELECT totals.*,
                    ROW_NUMBER() OVER (ORDER BY points DESC, wins DESC, player_id) AS position
             FROM totals
         )"
    )
}

fn grouped_standings_sql(
    key_col: &str,
    key_expr: &str,
    from_where: &str,
    group_by: &str,
) -> String {
    let totals = totals_cte();
    format!(
        "{totals}, grouped AS (
             SELECT {key_expr} AS {key_col},
                    SUM(t.points)::BIGINT AS points,
                    COUNT(*) AS drivers,
                    SUM(t.races)::BIGINT AS races,
                    SUM(t.wins)::BIGINT AS wins,
                    SUM(t.podiums)::BIGINT AS podiums,
                    ROUND(AVG(t.safety_rating))::SMALLINT AS avg_safety_rating
             FROM totals t
             {from_where}
             GROUP BY {group_by}
         ), grouped_ranked AS (
             SELECT grouped.*,
                    ROW_NUMBER() OVER (ORDER BY points DESC, wins DESC, drivers DESC, {key_col}) AS position
             FROM grouped
         )
         SELECT * FROM grouped_ranked ORDER BY position LIMIT $1 OFFSET $2"
    )
}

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
    /// Current clamped safety rating in hundredths (`0..=499`).
    pub safety_rating: i16,
}

/// One page of the standings, and how many drivers there are in all.
pub async fn standings(
    database: &impl ConnectionTrait,
    limit: u64,
    offset: u64,
) -> Result<(Vec<Standing>, u64), DbErr> {
    let total = ranked_count(database).await?;
    if limit == 0 {
        return Ok((Vec::new(), total));
    }
    let rows = Standing::find_by_statement(Statement::from_sql_and_values(
        DbBackend::Postgres,
        format!(
            "{} SELECT * FROM ranked ORDER BY position LIMIT $1 OFFSET $2",
            totals_cte()
        ),
        [limit_value(limit), limit_value(offset)],
    ))
    .all(database)
    .await?;
    Ok((rows, total))
}

/// A nation's place in the ZINC standings.
#[derive(Debug, Clone, FromQueryResult)]
pub struct NationStanding {
    pub position: i64,
    pub country_code: CountryCode,
    pub points: i64,
    pub drivers: i64,
    pub races: i64,
    pub wins: i64,
    pub podiums: i64,
    /// Mean safety rating (in hundredths) across ranked drivers in this nation.
    pub avg_safety_rating: i16,
}

/// One page of nation standings, and how many nations have raced in all.
pub async fn nation_standings(
    database: &impl ConnectionTrait,
    limit: u64,
    offset: u64,
) -> Result<(Vec<NationStanding>, u64), DbErr> {
    let total = count(
        database,
        "SELECT COUNT(DISTINCT UPPER(p.country_code)) AS count
         FROM zinc_round_entry e
         JOIN player p ON p.id = e.player_id
         WHERE p.country_code IS NOT NULL",
        [],
    )
    .await?;
    if limit == 0 {
        return Ok((Vec::new(), total));
    }
    let rows = NationStanding::find_by_statement(Statement::from_sql_and_values(
        DbBackend::Postgres,
        grouped_standings_sql(
            "country_code",
            "UPPER(p.country_code)",
            "JOIN player p ON p.id = t.player_id WHERE p.country_code IS NOT NULL",
            "UPPER(p.country_code)",
        ),
        [limit_value(limit), limit_value(offset)],
    ))
    .all(database)
    .await?;
    Ok((rows, total))
}

/// A team's place in the ZINC standings.
#[derive(Debug, Clone, FromQueryResult)]
pub struct TeamStanding {
    pub position: i64,
    pub team_id: i64,
    pub points: i64,
    pub drivers: i64,
    pub races: i64,
    pub wins: i64,
    pub podiums: i64,
    /// Mean safety rating (in hundredths) across ranked drivers in this team.
    pub avg_safety_rating: i16,
}

/// One page of active team standings, and how many active teams have raced in all.
pub async fn team_standings(
    database: &impl ConnectionTrait,
    limit: u64,
    offset: u64,
) -> Result<(Vec<TeamStanding>, u64), DbErr> {
    let total = count(
        database,
        "SELECT COUNT(DISTINCT t.id) AS count
         FROM zinc_round_entry e
         JOIN team_member tm ON tm.player_id = e.player_id
         JOIN team t ON t.id = tm.team_id
         WHERE t.status = 'active'",
        [],
    )
    .await?;
    if limit == 0 {
        return Ok((Vec::new(), total));
    }
    let rows = TeamStanding::find_by_statement(Statement::from_sql_and_values(
        DbBackend::Postgres,
        grouped_standings_sql(
            "team_id",
            "tm_t.id",
            "JOIN team_member tm ON tm.player_id = t.player_id
             JOIN team tm_t ON tm_t.id = tm.team_id
             WHERE tm_t.status = 'active'",
            "tm_t.id",
        ),
        [limit_value(limit), limit_value(offset)],
    ))
    .all(database)
    .await?;
    Ok((rows, total))
}

/// One row of the in-game `!top` / `!rank` leaderboard.
#[derive(Debug, Clone, FromQueryResult)]
pub struct TopRow {
    pub position: i64,
    pub uname: String,
    pub points: i64,
    pub safety_rating: i16,
}

/// One page of standings with LFS usernames, for `!top` / `!rank`.
pub async fn standings_page(
    database: &impl ConnectionTrait,
    limit: u64,
    offset: u64,
) -> Result<(Vec<TopRow>, u64), DbErr> {
    let rows = TopRow::find_by_statement(Statement::from_sql_and_values(
        DbBackend::Postgres,
        format!(
            "{}
             SELECT r.position, p.lfs_username AS uname, r.points, r.safety_rating
             FROM ranked r
             JOIN player p ON p.id = r.player_id
             ORDER BY r.position
             LIMIT $1 OFFSET $2",
            totals_cte()
        ),
        [limit_value(limit), limit_value(offset)],
    ))
    .all(database)
    .await?;
    let total = ranked_count(database).await?;
    Ok((rows, total))
}

/// How many drivers have a recorded ZINC race.
pub async fn ranked_count(database: &impl ConnectionTrait) -> Result<u64, DbErr> {
    count(
        database,
        "SELECT COUNT(DISTINCT player_id) AS count FROM zinc_round_entry",
        [],
    )
    .await
}

/// One driver's totals for in-game licensing and `!stats`, without scanning
/// other players.
#[derive(Debug, Clone, FromQueryResult)]
pub struct DriverTotals {
    pub points: i64,
    pub yellows: i64,
    pub collisions: i64,
    pub safety_rating: i16,
}

impl Default for DriverTotals {
    fn default() -> Self {
        Self {
            points: 0,
            yellows: 0,
            collisions: 0,
            safety_rating: SAFETY_NEUTRAL,
        }
    }
}

pub async fn driver_totals(
    database: &impl ConnectionTrait,
    player_id: i64,
) -> Result<DriverTotals, DbErr> {
    Ok(
        DriverTotals::find_by_statement(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT
                 COALESCE((SELECT SUM(points)::BIGINT FROM zinc_round_entry WHERE player_id = $1), 0) AS points,
                 COALESCE((SELECT COUNT(*) FROM zinc_incident WHERE player_id = $1 AND kind = 'yellow_flag'), 0) AS yellows,
                 COALESCE((SELECT COUNT(*) FROM zinc_incident WHERE player_id = $1 AND kind = 'collision'), 0) AS collisions,
                 COALESCE((SELECT safety_after FROM zinc_round_entry WHERE player_id = $1 ORDER BY round_id DESC LIMIT 1), $2)::SMALLINT AS safety_rating",
            [player_id.into(), SAFETY_NEUTRAL.into()],
        ))
        .one(database)
        .await?
        .unwrap_or_default(),
    )
}
