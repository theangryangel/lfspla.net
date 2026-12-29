//! Player activity and chart-achievement queries.

use crate::era_slug::EraSlug;

use lfsplanet_core::milliseconds::Milliseconds;

use lfsplanet_core::models::{
    Player,
    badge::{Model as BadgeAward, PlayerBadge},
};
use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, FromQueryResult, Statement};
use std::collections::HashMap;

/// Activity and current chart achievements for one player in an era.
#[derive(Debug, Clone, PartialEq, Eq, FromQueryResult)]
pub struct PlayerEraStats {
    pub era_id: i64,
    pub hotlaps: i64,
    pub personal_bests: i64,
    pub first_hotlap_at: time::OffsetDateTime,
    pub latest_hotlap_at: time::OffsetDateTime,
}

/// One of a player's strongest current personal-best chart results.
#[derive(Debug, Clone, PartialEq, Eq, FromQueryResult)]
pub struct PlayerChartResult {
    pub hotlap_id: i64,
    pub spr_original_filename: Option<String>,
    pub spr_public_id: Option<sea_orm::prelude::Uuid>,
    pub era_id: i64,
    pub era_slug: EraSlug,
    pub era_title: String,
    pub track: String,
    pub is_drag: bool,
    pub vehicle: String,
    pub lap_time_ms: Milliseconds,
    pub distance_to_world_record_ms: Milliseconds,
    pub position: i64,
    pub created_at: time::OffsetDateTime,
    pub game_version: crate::game_version::GameVersionCode,
    pub split_1_ms: Milliseconds,
    pub split_2_ms: Milliseconds,
    pub split_3_ms: Milliseconds,
    pub split_4_ms: Milliseconds,
    pub player_flags: crate::player_flags::PlayerFlagsBits,
    pub abs_enabled: Option<bool>,
    pub wind: Option<crate::models::hotlap::HotlapWind>,
    pub added_mass: Option<i16>,
    pub intake_restriction: Option<i16>,
}

#[allow(async_fn_in_trait)]
pub trait PlayerHotlapActivity: Sized {
    async fn list_badges_by_era(
        &self,
        database: &DatabaseConnection,
    ) -> Result<HashMap<Option<i64>, Vec<PlayerBadge>>, sea_orm::DbErr>;

    async fn list_era_stats(
        &self,
        database: &DatabaseConnection,
    ) -> Result<Vec<PlayerEraStats>, sea_orm::DbErr>;

    async fn list_chart_results(
        &self,
        database: &impl ConnectionTrait,
        era_id: Option<i64>,
        track: Option<&str>,
        vehicle: Option<&str>,
    ) -> Result<Vec<PlayerChartResult>, sea_orm::DbErr>;
}

impl PlayerHotlapActivity for Player {
    /// Returns this player's stored badges grouped by era.
    async fn list_badges_by_era(
        &self,
        database: &DatabaseConnection,
    ) -> Result<HashMap<Option<i64>, Vec<PlayerBadge>>, sea_orm::DbErr> {
        let mut result = HashMap::<_, Vec<_>>::new();
        for award in BadgeAward::resolved(database, None, vec![self.id], true).await? {
            result
                .entry(award.era_id)
                .or_default()
                .push(award.presentation());
        }
        Ok(result)
    }

    /// Summarises this player's activity by era.
    async fn list_era_stats(
        &self,
        database: &DatabaseConnection,
    ) -> Result<Vec<PlayerEraStats>, sea_orm::DbErr> {
        let sql = r"
WITH activity AS (
    SELECT
        era_id,
        COUNT(*)::BIGINT AS hotlaps,
        MIN(created_at) AS first_hotlap_at,
        MAX(created_at) AS latest_hotlap_at
    FROM hotlap
    WHERE player_id = $1
      AND state = 'valid'
    GROUP BY era_id
),
personal_bests AS (
    SELECT chart.era_id, COUNT(*)::BIGINT AS personal_bests
    FROM hotlap_personal_best JOIN chart ON chart.id = chart_id
    WHERE player_id = $1
    GROUP BY era_id
)
SELECT
    activity.era_id,
    activity.hotlaps,
    personal_bests.personal_bests,
    activity.first_hotlap_at,
    activity.latest_hotlap_at
FROM activity
JOIN personal_bests USING (era_id)
ORDER BY activity.era_id DESC
";
        PlayerEraStats::find_by_statement(Statement::from_sql_and_values(
            DbBackend::Postgres,
            sql,
            [self.id.into()],
        ))
        .all(database)
        .await
    }

    /// Lists this player's current chart positions within optional chart filters.
    /// Stored PB positions are the authority, including chart tie breaks.
    async fn list_chart_results(
        &self,
        database: &impl ConnectionTrait,
        era_id: Option<i64>,
        track: Option<&str>,
        vehicle: Option<&str>,
    ) -> Result<Vec<PlayerChartResult>, sea_orm::DbErr> {
        let sql = r"
SELECT
    hotlap.id AS hotlap_id,
    spr.public_id AS spr_public_id,
    spr.original_filename AS spr_original_filename,
    chart.era_id,
    era.slug AS era_slug,
    era.title AS era_title,
    chart.track_id AS track,
    track.is_drag AS is_drag,
    chart.vehicle_id AS vehicle,
    hotlap.lap_time_ms,
    hotlap.lap_time_ms - record.lap_time_ms AS distance_to_world_record_ms,
    pb.position,
    hotlap.created_at,
    hotlap.game_version,
    hotlap.split_1_ms,
    hotlap.split_2_ms,
    hotlap.split_3_ms,
    hotlap.split_4_ms,
    hotlap.player_flags,
    hotlap.abs_enabled,
    hotlap.wind,
    hotlap.added_mass,
    hotlap.intake_restriction
FROM hotlap_personal_best pb
JOIN chart ON chart.id = pb.chart_id
JOIN track ON track.id = chart.track_id
JOIN era ON era.id = chart.era_id
JOIN hotlap ON hotlap.id = pb.hotlap_id
LEFT JOIN attachment spr ON spr.id = hotlap.spr_attachment_id
JOIN hotlap_personal_best leader
  ON leader.chart_id = pb.chart_id AND leader.position = 1
JOIN hotlap record ON record.id = leader.hotlap_id
WHERE pb.player_id = $1
  AND ($2::BIGINT IS NULL OR chart.era_id = $2)
  AND ($3::TEXT IS NULL OR chart.track_id = $3)
  AND ($4::TEXT IS NULL OR chart.vehicle_id = $4)
ORDER BY pb.position, hotlap.created_at DESC, chart.era_id DESC, chart.track_id, chart.vehicle_id
";
        PlayerChartResult::find_by_statement(Statement::from_sql_and_values(
            DbBackend::Postgres,
            sql,
            [
                self.id.into(),
                era_id.into(),
                track.map(str::to_owned).into(),
                vehicle.map(str::to_owned).into(),
            ],
        ))
        .all(database)
        .await
    }
}
