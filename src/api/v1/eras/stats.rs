//! Cached, public statistics for one era.
use crate::api::{ApiError, ApiState, ErrorResponse, ListResponse, extractors as extract};
use axum::{Json, extract::State};
use axum_response_cache::CacheLayer;
use serde::Serialize;
use std::time::Duration;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct EraStatsResponse {
    /// All validated laps in this era, including older personal bests and imports.
    validated_hotlaps: i64,
    /// Configured rankings in this era.
    rankings: i64,
    /// Distinct charts offered by at least one ranking, including unclaimed charts.
    charts: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct MonthlyLapCountResponse {
    /// First day of the UTC submission month, in YYYY-MM-DD form.
    month: String,
    /// All currently validated submissions, including imports and older personal bests.
    validated_laps: i64,
}

#[utoipa::path(
    get, path = "/api/v1/eras/{era}/activity",
    operation_id = "get_era_activity", tag = "eras",
    params(("era" = String, Path, description = "Era slug")),
    responses(
        (status = 200, description = "Currently validated laps by UTC submission month, including empty months between first and last submissions; cached for up to one hour", body = ListResponse<MonthlyLapCountResponse>),
        (status = 404, description = "Era not found", body = ErrorResponse)
    )
)]
pub(crate) async fn get_era_activity(
    extract::Era(era): extract::Era,
    State(state): State<ApiState>,
) -> Result<Json<ListResponse<MonthlyLapCountResponse>>, ApiError> {
    let rows = era.monthly_lap_counts(&state.database).await?;
    Ok(Json(ListResponse::from(
        rows.into_iter()
            .map(|row| MonthlyLapCountResponse {
                month: row.month,
                validated_laps: row.validated_laps,
            })
            .collect::<Vec<_>>(),
    )))
}

pub(super) fn router() -> OpenApiRouter<ApiState> {
    OpenApiRouter::new()
        .routes(routes!(get_era_stats))
        .routes(routes!(get_era_activity))
        .route_layer(
            // Public, unfiltered totals: share the homepage's one-hour lifetime.
            // Include the era path but ignore query strings and authentication.
            CacheLayer::with_lifespan_and_keyer(
                Duration::from_hours(1),
                |request: &axum::extract::Request| {
                    (request.method().clone(), request.uri().path().to_owned())
                },
            ),
        )
}

#[utoipa::path(
    get, path = "/api/v1/eras/{era}/stats", operation_id = "get_era_stats", tag = "eras",
    params(("era" = String, Path, description = "Era slug")),
    responses(
        (status = 200, description = "Era statistics, cached for up to one hour", body = EraStatsResponse),
        (status = 404, description = "Era not found", body = ErrorResponse),
        (status = 500, description = "Statistics could not be loaded", body = ErrorResponse)
    )
)]
#[allow(clippy::similar_names)] // `state` is the axum extractor convention.
pub(crate) async fn get_era_stats(
    extract::Era(era): extract::Era,
    State(state): State<ApiState>,
) -> Result<Json<EraStatsResponse>, ApiError> {
    let stats = era
        .stats(&state.database)
        .await
        .map_err(ApiError::database)?;
    Ok(Json(EraStatsResponse {
        validated_hotlaps: stats.validated_hotlaps,
        rankings: stats.rankings,
        charts: stats.charts,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tower::ServiceExt;

    #[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
    #[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
    async fn lap_activity_counts_valid_submissions_by_utc_month_and_fills_gaps(
        pool: sqlx::PgPool,
    ) -> anyhow::Result<()> {
        sqlx::raw_sql(lfsplanet_hotlaps::test_support::FIXTURE_SQL)
            .execute(&pool)
            .await?;
        let state = ApiState::for_tests(sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(
            pool.clone(),
        ));
        let app =
            || crate::api::router(state.hotlaps.max_spr_upload_bytes()).with_state(state.clone());
        let path = "/api/v1/eras/2026-09-23/activity";
        let cached = app();
        assert_eq!(
            body(&cached, path).await.1,
            serde_json::json!({"items": []})
        );
        sqlx::raw_sql(
            r"
            UPDATE hotlap SET state = 'invalid';
            INSERT INTO era (slug, title, version_requirement, installation_id)
                VALUES ('other-activity-era', 'Other activity', '<0.7A', '0.7');
            INSERT INTO chart (era_id, track_id, vehicle_id)
                SELECT id, 'BL1', 'XFG' FROM era WHERE slug = 'other-activity-era';
            INSERT INTO hotlap (
                player_id, era_id, chart_id, track, vehicle, raw_vehicle_name, lap_time_ms,
                split_1_ms, split_2_ms, split_3_ms, split_4_ms, source, fingerprint,
                steering, abs_enabled, player_flags, game_version, state, created_at
            ) SELECT player.id, chart.era_id, chart.id, 'BL1', 'XFG', 'Test', 60000,
                0, 0, 0, 0, 'demo', 'demo:activity:' || chart.era_id || ':' || dates.id,
                'wheel', false, 0, '0.7A', 'valid', dates.submitted::timestamptz
            FROM chart CROSS JOIN player CROSS JOIN (VALUES
                (1, '2024-02-01T00:30:00+01:00'),
                (2, '2024-03-10T12:00:00Z'),
                (3, '2024-03-10T13:00:00Z')
            ) dates(id, submitted)
            WHERE player.lfs_username = 'worker-test';
        ",
        )
        .execute(&pool)
        .await?;
        // Activity shares stats' one-hour cache and ignores query strings.
        assert_eq!(
            body(&cached, &format!("{path}?irrelevant=1")).await.1,
            serde_json::json!({"items": []})
        );
        // Another era has its own cache entry.
        assert_eq!(
            body(&cached, "/api/v1/eras/other-activity-era/activity")
                .await
                .1["items"][0]["validated_laps"],
            1
        );
        // A fresh router bypasses the empty response cached above.
        let (status, result) = body(&app(), path).await;
        assert_eq!(status, axum::http::StatusCode::OK);
        assert_eq!(
            result,
            serde_json::json!({"items": [
                {"month": "2024-01-01", "validated_laps": 1},
                {"month": "2024-02-01", "validated_laps": 0},
                {"month": "2024-03-01", "validated_laps": 2}
            ]})
        );
        assert_eq!(
            body(&app(), "/api/v1/eras/missing/activity").await.0,
            axum::http::StatusCode::NOT_FOUND
        );
        Ok(())
    }

    async fn body(app: &axum::Router, path: &str) -> (axum::http::StatusCode, serde_json::Value) {
        let response = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .uri(path)
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
            .await
            .unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    #[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
    #[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
    async fn era_stats_count_and_cache_independently(pool: sqlx::PgPool) -> anyhow::Result<()> {
        sqlx::raw_sql(lfsplanet_hotlaps::test_support::FIXTURE_SQL)
            .execute(&pool)
            .await?;
        sqlx::raw_sql(r"
            UPDATE hotlap SET state = 'valid', hlvc_result_code = 1, finished_at = now();
            INSERT INTO era (slug, title, version_requirement, installation_id)
                VALUES ('empty-era', 'Empty', '>=0.7A', '0.7');
            INSERT INTO ranking (era_id, slug, position, title, description, benchmark_percent, nation_max_points, nation_driver_limit)
                SELECT id, 'shared', 1, 'Shared chart', 'A second ranking using the same chart', 103, 10, 3 FROM era WHERE slug = '2026-09-23';
            INSERT INTO ranking_chart_membership (era_id, ranking_id, position, chart_id)
                SELECT ranking.era_id, ranking.id, 0, chart.id FROM ranking
                JOIN chart ON chart.era_id = ranking.era_id WHERE ranking.slug = 'shared';
            INSERT INTO chart (era_id, track_id, vehicle_id)
                SELECT id, 'BL1', 'XFG' FROM era WHERE slug = 'empty-era';
        ").execute(&pool).await?;
        let state = ApiState::for_tests(sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(
            pool.clone(),
        ));
        let app =
            crate::api::router(state.hotlaps.max_spr_upload_bytes()).with_state(state.clone());
        let (status, totals) = body(&app, "/api/v1/eras/2026-09-23/stats").await;
        assert_eq!(status, axum::http::StatusCode::OK);
        assert_eq!(
            totals,
            serde_json::json!({"validated_hotlaps": 1, "rankings": 2, "charts": 1})
        );
        assert_eq!(
            body(&app, "/api/v1/eras/empty-era/stats").await.1,
            serde_json::json!({"validated_hotlaps": 0, "rankings": 0, "charts": 0})
        );
        sqlx::query("DELETE FROM hotlap").execute(&pool).await?;
        assert_eq!(
            body(&app, "/api/v1/eras/2026-09-23/stats?irrelevant=1")
                .await
                .1,
            totals
        );
        let fresh = crate::api::router(state.hotlaps.max_spr_upload_bytes()).with_state(state);
        assert_eq!(
            body(&fresh, "/api/v1/eras/2026-09-23/stats").await.1["validated_hotlaps"],
            0
        );
        assert_eq!(
            body(&app, "/api/v1/eras/missing/stats").await.0,
            axum::http::StatusCode::NOT_FOUND
        );
        Ok(())
    }
}
