//! Era-wide holders of current individual-chart world records.

use crate::api::{
    ApiError, ApiState, ErrorResponse, PaginatedResponse, PaginationQuery, extractors as extract,
    v1::PlayerSummary,
};
use axum::{
    Json,
    extract::{Query, State},
};
use lfsplanet_core::models::player::{Column as PlayerColumn, Entity as PlayerEntity};
use lfsplanet_hotlaps::models::era::rank_world_record_holders;
use sea_orm::{
    AccessMode, ColumnTrait, EntityTrait, IsolationLevel, QueryFilter, TransactionTrait,
};
use serde::Serialize;
use std::collections::HashMap;
use utoipa::ToSchema;
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct WorldRecordHolderResponse {
    /// Competition rank by record count; equal counts share a position.
    position: u64,
    player: PlayerSummary,
    /// Number of eligible charts on which this driver currently ranks first.
    world_records: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct NationWorldRecordHolderResponse {
    position: i64,
    country_code: String,
    world_records: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct TeamWorldRecordHolderResponse {
    position: i64,
    team: crate::api::v1::teams::TeamSummary,
    world_records: i64,
}

#[utoipa::path(
    get, path = "/api/v1/eras/{era}/world-records/nations",
    operation_id = "list_era_nation_world_record_holders", tag = "ranking",
    params(("era" = String, Path, description = "Era slug"), PaginationQuery),
    responses(
        (status = 200, description = "Current world records grouped by current player nation; equal counts share a position", body = PaginatedResponse<NationWorldRecordHolderResponse>),
        (status = 400, description = "Invalid pagination", body = ErrorResponse),
        (status = 404, description = "Era not found", body = ErrorResponse)
    )
)]
pub(crate) async fn nations(
    extract::Era(era): extract::Era,
    Query(pagination): Query<PaginationQuery>,
    State(state): State<ApiState>,
) -> Result<Json<PaginatedResponse<NationWorldRecordHolderResponse>>, ApiError> {
    let offset = pagination.offset()?;
    let holders = era
        .list_nation_world_record_holders(&state.database)
        .await?;
    let total = holders.len() as u64;
    let items = holders
        .into_iter()
        .skip(usize::try_from(offset).unwrap_or(usize::MAX))
        .take(usize::try_from(pagination.per_page).expect("validated per_page is at most 100"))
        .map(|holder| NationWorldRecordHolderResponse {
            position: holder.position,
            country_code: holder.country_code,
            world_records: holder.world_records,
        })
        .collect();
    Ok(Json(PaginatedResponse {
        items,
        pagination: pagination.metadata(total),
    }))
}

#[utoipa::path(
    get, path = "/api/v1/eras/{era}/world-records/teams",
    operation_id = "list_era_team_world_record_holders", tag = "ranking",
    params(("era" = String, Path, description = "Era slug"), PaginationQuery),
    responses(
        (status = 200, description = "Current world records held by members of active teams. Current membership applies; a player contributes to every team they belong to", body = PaginatedResponse<TeamWorldRecordHolderResponse>),
        (status = 400, description = "Invalid pagination", body = ErrorResponse),
        (status = 404, description = "Era not found", body = ErrorResponse)
    )
)]
pub(crate) async fn teams(
    extract::Era(era): extract::Era,
    Query(pagination): Query<PaginationQuery>,
    State(state): State<ApiState>,
) -> Result<Json<PaginatedResponse<TeamWorldRecordHolderResponse>>, ApiError> {
    let offset = pagination.offset()?;
    let transaction = state
        .database
        .begin_with_config(
            Some(IsolationLevel::RepeatableRead),
            Some(AccessMode::ReadOnly),
        )
        .await?;
    let holders = era.list_team_world_record_holders(&transaction).await?;
    let total = holders.len() as u64;
    let page: Vec<_> = holders
        .into_iter()
        .skip(usize::try_from(offset).unwrap_or(usize::MAX))
        .take(usize::try_from(pagination.per_page).expect("validated per_page is at most 100"))
        .collect();
    let mut teams = crate::api::v1::teams::TeamSummary::load_by_ids(
        &transaction,
        page.iter().map(|holder| holder.team_id),
    )
    .await?;
    let items = page
        .into_iter()
        .map(|holder| {
            let team = teams.remove(&holder.team_id).ok_or_else(|| {
                ApiError::database(sea_orm::DbErr::Type(format!(
                    "missing WR team {}",
                    holder.team_id
                )))
            })?;
            Ok(TeamWorldRecordHolderResponse {
                position: holder.position,
                team,
                world_records: holder.world_records,
            })
        })
        .collect::<Result<Vec<_>, ApiError>>()?;
    transaction.commit().await?;
    Ok(Json(PaginatedResponse {
        items,
        pagination: pagination.metadata(total),
    }))
}

#[utoipa::path(
    get,
    path = "/api/v1/eras/{era}/world-records",
    operation_id = "list_era_world_record_holders",
    tag = "ranking",
    params(("era" = String, Path, description = "Era slug"), PaginationQuery),
    responses(
        (status = 200, description = "Current world record holders, most records first", body = PaginatedResponse<WorldRecordHolderResponse>),
        (status = 400, description = "Invalid pagination", body = ErrorResponse),
        (status = 404, description = "Era not found", body = ErrorResponse)
    )
)]
pub(crate) async fn list(
    extract::Era(era): extract::Era,
    Query(pagination): Query<PaginationQuery>,
    State(state): State<ApiState>,
) -> Result<Json<PaginatedResponse<WorldRecordHolderResponse>>, ApiError> {
    let offset = pagination.offset()?;
    let transaction = state
        .database
        .begin_with_config(
            Some(IsolationLevel::RepeatableRead),
            Some(AccessMode::ReadOnly),
        )
        .await
        .map_err(ApiError::database)?;
    // Reuse the chart podium rules and the shared ranker so this table, the
    // Gold badge, and the world record leader badge cannot disagree about who
    // owns a record. Each chart contributes exactly one first place.
    let counts = era
        .list_podium_counts(&transaction)
        .await
        .map_err(ApiError::database)?;
    let standings = rank_world_record_holders(&counts);
    let total = standings.len() as u64;
    let page: Vec<_> = standings
        .into_iter()
        .skip(usize::try_from(offset).unwrap_or(usize::MAX))
        .take(usize::try_from(pagination.per_page).expect("validated per_page is at most 100"))
        .collect();
    let mut players: HashMap<_, _> = PlayerEntity::find()
        .filter(PlayerColumn::Id.is_in(page.iter().map(|holder| holder.player_id)))
        .all(&transaction)
        .await
        .map_err(ApiError::database)?
        .into_iter()
        .map(|player| (player.id, player))
        .collect();
    let items = page
        .into_iter()
        .map(|holder| {
            let player = players.remove(&holder.player_id).ok_or_else(|| {
                ApiError::database(sea_orm::DbErr::Type(format!(
                    "missing WR holder {}",
                    holder.player_id
                )))
            })?;
            Ok(WorldRecordHolderResponse {
                position: holder.position,
                player: player.into(),
                world_records: holder.world_records,
            })
        })
        .collect::<Result<Vec<_>, ApiError>>()?;
    transaction.commit().await.map_err(ApiError::database)?;
    Ok(Json(PaginatedResponse {
        items,
        pagination: pagination.metadata(total),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use tower::ServiceExt;

    async fn get(state: &ApiState, suffix: &str) -> (StatusCode, serde_json::Value) {
        let app = super::super::router(state.hotlaps.max_spr_upload_bytes())
            .with_state(state.clone())
            .split_for_parts()
            .0;
        let response = app
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/eras/2026-09-23/world-records{suffix}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    #[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
    #[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
    async fn grouped_world_records_use_current_holders_rosters_and_shared_positions(
        pool: sqlx::PgPool,
    ) -> anyhow::Result<()> {
        sqlx::raw_sql(lfsplanet_hotlaps::test_support::FIXTURE_SQL)
            .execute(&pool)
            .await?;
        let database = sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(pool.clone());
        let state = ApiState::for_tests(database.clone());
        assert_eq!(
            get(&state, "/teams").await.1["items"],
            serde_json::json!([])
        );
        assert_eq!(
            get(&state, "/nations").await.1["items"],
            serde_json::json!([])
        );
        sqlx::raw_sql(r"
            UPDATE player SET country_code = 'GB' WHERE lfs_username = 'worker-test';
            INSERT INTO player (lfs_username, display_name, country_code)
                VALUES ('second-holder', 'Second Holder', 'DE');
            INSERT INTO vehicle (id, kind, name, normalized_name, license)
                VALUES ('XRG', 'standard', 'XR GT', 'xr gt', 'demo'),
                       ('XRT', 'standard', 'XR GT Turbo', 'xr gt turbo', 's1') ON CONFLICT DO NOTHING;
            INSERT INTO chart (era_id, track_id, vehicle_id)
                SELECT id, 'BL1', vehicle FROM era CROSS JOIN (VALUES ('XRG'), ('XRT')) v(vehicle)
                WHERE slug = '2026-09-23';
            INSERT INTO hotlap (
                player_id, era_id, chart_id, track, vehicle, raw_vehicle_name, lap_time_ms,
                split_1_ms, split_2_ms, split_3_ms, split_4_ms, spr_attachment_id, source, fingerprint,
                steering, abs_enabled, player_flags, game_version, state
            ) SELECT player.id, chart.era_id, chart.id, 'BL1', chart.vehicle_id, 'Test', 60000,
                0, 0, 0, 0, (SELECT id FROM attachment WHERE object_key = 'missing.spr'), 'upload', md5(chart.id::text) || md5(chart.id::text),
                'wheel', false, 0, '0.7A', 'pending'
              FROM chart JOIN era ON era.id = chart.era_id
              JOIN player ON player.lfs_username = CASE WHEN chart.vehicle_id = 'XRT' THEN 'second-holder' ELSE 'worker-test' END
              WHERE era.slug = '2026-09-23' AND chart.vehicle_id IN ('XRG', 'XRT');
            UPDATE hotlap SET state = 'valid', hlvc_result_code = 1, finished_at = now();
            INSERT INTO team (name, status) VALUES ('WR Alpha', 'active'), ('WR Beta', 'active'),
                ('WR Gamma', 'active'), ('WR Delta', 'active'), ('WR Disbanded', 'disbanded');
            INSERT INTO team_member (team_id, player_id)
                SELECT team.id, player.id FROM team CROSS JOIN player
                WHERE (team.name = 'WR Alpha' AND player.lfs_username IN ('worker-test', 'second-holder'))
                   OR (team.name IN ('WR Beta', 'WR Gamma', 'WR Disbanded') AND player.lfs_username = 'worker-test')
                   OR (team.name = 'WR Delta' AND player.lfs_username = 'second-holder');
        ").execute(&pool).await?;
        let era = lfsplanet_hotlaps::models::era::Entity::find()
            .filter(lfsplanet_hotlaps::models::era::Column::Slug.eq("2026-09-23"))
            .one(&database)
            .await?
            .unwrap();
        era.rebuild_personal_bests(&database).await?;
        let (status, teams) = get(&state, "/teams").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(teams["pagination"]["total_items"], 4);
        let rows = teams["items"].as_array().unwrap();
        assert_eq!(
            rows.iter()
                .map(|r| (
                    r["position"].as_i64().unwrap(),
                    r["world_records"].as_i64().unwrap()
                ))
                .collect::<Vec<_>>(),
            vec![(1, 3), (2, 2), (2, 2), (4, 1)]
        );
        assert_eq!(rows[0]["team"]["name"], "WR Alpha");
        assert_eq!(rows[0]["team"]["member_count"], 2);
        let (_, page) = get(&state, "/teams?per_page=1&page=3").await;
        assert_eq!(page["items"][0]["position"], 2);
        assert_eq!(page["pagination"]["total_pages"], 4);
        assert_eq!(
            get(&state, "/teams?page=5&per_page=1").await.1["items"],
            serde_json::json!([])
        );
        assert_eq!(
            get(&state, "/teams?per_page=0").await.0,
            StatusCode::BAD_REQUEST
        );
        let (_, nations) = get(&state, "/nations").await;
        assert_eq!(nations["items"][0]["country_code"], "GB");
        assert_eq!(nations["items"][0]["world_records"], 2);
        assert_eq!(nations["items"][1]["world_records"], 1);
        let (_, personal) = get(&state, "").await;
        assert_eq!(personal["items"][0]["world_records"], 2);
        // Membership and nationality changes apply immediately, even to older records.
        sqlx::raw_sql(
            r"
            DELETE FROM team_member WHERE team_id = (SELECT id FROM team WHERE name = 'WR Alpha')
                AND player_id = (SELECT id FROM player WHERE lfs_username = 'worker-test');
            UPDATE team SET status = 'disbanded' WHERE name = 'WR Beta';
            UPDATE player SET country_code = NULL WHERE lfs_username = 'worker-test';
        ",
        )
        .execute(&pool)
        .await?;
        let (_, teams) = get(&state, "/teams").await;
        assert_eq!(teams["pagination"]["total_items"], 3);
        assert_eq!(teams["items"][0]["team"]["name"], "WR Gamma");
        assert_eq!(teams["items"][1]["position"], 2);
        assert_eq!(teams["items"][2]["position"], 2);
        let (_, nations) = get(&state, "/nations").await;
        assert_eq!(nations["pagination"]["total_items"], 1);
        assert_eq!(nations["items"][0]["country_code"], "DE");
        Ok(())
    }
}
