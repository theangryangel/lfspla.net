//! Every driver who has raced, loaded once at startup so ZINC's handlers
//! (the join check above all) never wait on the database. ZINC keeps it
//! current in memory from there.

use std::collections::HashMap;

use sea_orm::{DatabaseConnection, DbBackend, FromQueryResult, Statement};

use crate::zinc::Driver;

#[derive(FromQueryResult)]
struct Row {
    id: i64,
    uname: String,
    points: i64,
    races: i64,
    wins: i64,
    yellows: i64,
    collisions: i64,
}

const STANDINGS: &str = "
SELECT p.id,
       p.lfs_username AS uname,
       e.points,
       e.races,
       e.wins,
       COALESCE(i.yellows, 0) AS yellows,
       COALESCE(i.collisions, 0) AS collisions
FROM player p
JOIN (
    SELECT player_id,
           SUM(points)::BIGINT AS points,
           COUNT(*) AS races,
           COUNT(*) FILTER (WHERE finish_position = 1) AS wins
    FROM zinc_round_entry
    GROUP BY player_id
) e ON e.player_id = p.id
LEFT JOIN (
    SELECT player_id,
           COUNT(*) FILTER (WHERE kind = 'yellow_flag') AS yellows,
           COUNT(*) FILTER (WHERE kind = 'collision') AS collisions
    FROM zinc_incident
    GROUP BY player_id
) i ON i.player_id = p.id
";

/// Every driver with a ZINC record, by LFS username.
pub async fn load(database: &DatabaseConnection) -> anyhow::Result<HashMap<String, Driver>> {
    let count = |n: i64| u32::try_from(n).unwrap_or(u32::MAX);
    Ok(
        Row::find_by_statement(Statement::from_string(DbBackend::Postgres, STANDINGS))
            .all(database)
            .await?
            .into_iter()
            .map(|row| {
                (
                    row.uname,
                    Driver {
                        points: count(row.points),
                        races: count(row.races),
                        wins: count(row.wins),
                        order: row.id,
                        yellows: count(row.yellows),
                        collisions: count(row.collisions),
                    },
                )
            })
            .collect(),
    )
}
