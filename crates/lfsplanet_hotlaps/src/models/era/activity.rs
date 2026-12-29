//! Current chart achievements derived for one ranking era.

use crate::models::Era;
use lfsplanet_core::country::CountryCode;
use sea_orm::{ConnectionTrait, DbBackend, FromQueryResult, Statement};

/// Counts each player's current first, second, and third places across all
/// individual charts in an era.
#[derive(Debug, Clone, PartialEq, Eq, FromQueryResult)]
pub struct PodiumCounts {
    pub player_id: i64,
    /// The imported source order used to resolve equal aggregate counts.
    pub first_hotlap_id: i64,
    pub firsts: i64,
    pub seconds: i64,
    pub thirds: i64,
}

/// One of the era's leading holders of current individual-chart world records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorldRecordHolder {
    /// Competition rank by record count; equal counts share a position.
    pub position: u64,
    pub player_id: i64,
    /// Number of eligible charts on which this driver currently ranks first.
    pub world_records: i64,
}

/// Current records grouped by the holder's current nation.
#[derive(Debug, Clone, PartialEq, Eq, FromQueryResult)]
pub struct NationWorldRecordHolder {
    pub position: i64,
    pub country_code: CountryCode,
    pub world_records: i64,
}

/// Current records grouped by the holder's current active teams.
#[derive(Debug, Clone, PartialEq, Eq, FromQueryResult)]
pub struct TeamWorldRecordHolder {
    pub position: i64,
    pub team_id: i64,
    pub world_records: i64,
}

/// Ranks an era's world record holders by record count, most records first.
///
/// Shared by the world record table and the world record leader badge so the
/// two cannot disagree about who leads. Drivers holding no record are omitted.
pub fn rank_world_record_holders(counts: &[PodiumCounts]) -> Vec<WorldRecordHolder> {
    let mut holders = counts
        .iter()
        .filter(|row| row.firsts > 0)
        .map(|row| WorldRecordHolder {
            position: 0,
            player_id: row.player_id,
            world_records: row.firsts,
        })
        .collect::<Vec<_>>();
    // `sort_by_key` is stable, so equal counts retain the source hotlap order
    // supplied by `list_podium_counts`, as PHP's `asort()` did.
    holders.sort_by_key(|holder| std::cmp::Reverse(holder.world_records));
    let mut position = 0;
    let mut previous = None;
    for (index, holder) in holders.iter_mut().enumerate() {
        if previous != Some(holder.world_records) {
            position = index as u64 + 1;
            previous = Some(holder.world_records);
        }
        holder.position = position;
    }
    holders
}

/// A player with exactly one published hotlap in an era.
#[derive(Debug, Clone, PartialEq, Eq, FromQueryResult)]
struct SingleHotlapPlayer {
    player_id: i64,
}

impl Era {
    pub async fn list_nation_world_record_holders<C: ConnectionTrait>(
        &self,
        database: &C,
    ) -> Result<Vec<NationWorldRecordHolder>, sea_orm::DbErr> {
        NationWorldRecordHolder::find_by_statement(Statement::from_sql_and_values(
            DbBackend::Postgres,
            r"
WITH totals AS (
    SELECT player.country_code, COUNT(*)::BIGINT AS world_records
    FROM hotlap_personal_best best
    JOIN chart ON chart.id = best.chart_id
    JOIN track ON track.id = chart.track_id AND NOT track.is_drag
    JOIN player ON player.id = best.player_id
    WHERE chart.era_id = $1 AND best.position = 1 AND player.country_code IS NOT NULL
    GROUP BY player.country_code
)
SELECT RANK() OVER (ORDER BY world_records DESC) AS position, country_code, world_records
FROM totals ORDER BY position, country_code
",
            [self.id.into()],
        ))
        .all(database)
        .await
    }

    pub async fn list_team_world_record_holders<C: ConnectionTrait>(
        &self,
        database: &C,
    ) -> Result<Vec<TeamWorldRecordHolder>, sea_orm::DbErr> {
        TeamWorldRecordHolder::find_by_statement(Statement::from_sql_and_values(
            DbBackend::Postgres,
            r"
WITH totals AS (
    SELECT team.id AS team_id, COUNT(*)::BIGINT AS world_records
    FROM hotlap_personal_best best
    JOIN chart ON chart.id = best.chart_id
    JOIN track ON track.id = chart.track_id AND NOT track.is_drag
    JOIN team_member ON team_member.player_id = best.player_id
    JOIN team ON team.id = team_member.team_id AND team.status = 'active'
    WHERE chart.era_id = $1 AND best.position = 1
    GROUP BY team.id
)
SELECT RANK() OVER (ORDER BY world_records DESC) AS position, team_id, world_records
FROM totals ORDER BY position, team_id
",
            [self.id.into()],
        ))
        .all(database)
        .await
    }

    /// Counts each player's current individual-chart podium positions.
    pub async fn list_podium_counts<C: ConnectionTrait>(
        &self,
        database: &C,
    ) -> Result<Vec<PodiumCounts>, sea_orm::DbErr> {
        let sql = r"
WITH player_order AS (
    -- Preserve the order in which players first appeared in the source data,
    -- matching PHP's stable asort() tie behaviour.
    SELECT hotlap.player_id, MIN(hotlap.id) AS first_hotlap_id
    FROM hotlap
    WHERE hotlap.era_id = $1
      AND hotlap.state = 'valid'
    GROUP BY hotlap.player_id
)
SELECT
    podiums.player_id,
    player_order.first_hotlap_id,
    COUNT(*) FILTER (WHERE position = 1)::BIGINT AS firsts,
    COUNT(*) FILTER (WHERE position = 2)::BIGINT AS seconds,
    COUNT(*) FILTER (WHERE position = 3)::BIGINT AS thirds
FROM hotlap_personal_best podiums
JOIN chart ON chart.id = podiums.chart_id
JOIN track ON track.id = chart.track_id AND NOT track.is_drag
JOIN player_order USING (player_id)
WHERE chart.era_id = $1 AND position BETWEEN 1 AND 3
GROUP BY podiums.player_id, player_order.first_hotlap_id
ORDER BY player_order.first_hotlap_id, podiums.player_id
";

        PodiumCounts::find_by_statement(Statement::from_sql_and_values(
            DbBackend::Postgres,
            sql,
            [self.id.into()],
        ))
        .all(database)
        .await
    }

    /// Lists players with exactly one published hotlap in this era.
    pub async fn list_single_hotlap_player_ids<C: ConnectionTrait>(
        &self,
        database: &C,
    ) -> Result<Vec<i64>, sea_orm::DbErr> {
        let sql = r"
SELECT player_id
FROM hotlap
WHERE era_id = $1
  AND state = 'valid'
GROUP BY player_id
HAVING COUNT(*) = 1
ORDER BY player_id
";

        SingleHotlapPlayer::find_by_statement(Statement::from_sql_and_values(
            DbBackend::Postgres,
            sql,
            [self.id.into()],
        ))
        .all(database)
        .await
        .map(|players| players.into_iter().map(|player| player.player_id).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counts(player_id: i64, first_hotlap_id: i64, firsts: i64) -> PodiumCounts {
        PodiumCounts {
            player_id,
            first_hotlap_id,
            firsts,
            seconds: 0,
            thirds: 0,
        }
    }

    #[test]
    fn holders_rank_by_record_count_with_shared_positions() {
        // (player_id, first_hotlap_id, firsts) -> (position, player_id)
        for (input, expected) in [
            (
                vec![(1, 10, 2), (2, 20, 9), (3, 30, 5)],
                vec![(1, 2), (2, 3), (3, 1)],
            ),
            // Drivers without a record are omitted.
            (vec![(1, 10, 0), (2, 20, 3)], vec![(1, 2)]),
            // Equal counts share a position and skip the next.
            (
                vec![(1, 10, 4), (2, 20, 4), (3, 30, 4), (4, 40, 1)],
                vec![(1, 1), (1, 2), (1, 3), (4, 4)],
            ),
            // Ties keep the source hotlap order.
            (vec![(9, 10, 6), (4, 20, 6)], vec![(1, 9), (1, 4)]),
        ] {
            let input = input
                .into_iter()
                .map(|(player, hotlap, firsts)| counts(player, hotlap, firsts))
                .collect::<Vec<_>>();
            let ranked = rank_world_record_holders(&input);
            assert_eq!(
                ranked
                    .iter()
                    .map(|holder| (holder.position, holder.player_id))
                    .collect::<Vec<_>>(),
                expected
            );
        }
        let ranked = rank_world_record_holders(&[counts(2, 20, 3)]);
        assert_eq!(ranked[0].world_records, 3);
    }
}
