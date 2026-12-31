//! Page-paginated best-hotlap leaderboard for one era-scoped chart.

use super::response::Chart;

use crate::web::{
    ApiError, ErrorResponse, PaginatedResponse, PaginationQuery, WebState, extractors as extract,
    v1::hotlaps::{
        query::{controller_filter, country_filter},
        response::{Hotlap, RankingContribution, list_response},
    },
};
use axum::{
    Json,
    extract::{Path, Query, State},
};
use lfsplanet_core::ordering::Ordering;
use lfsplanet_hotlaps::models::{
    Hotlap as HotlapModel,
    hotlap::{HotlapListColumn, HotlapListFilters, HotlapListPage},
};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

/// Builds era-scoped chart routes.
pub(super) fn router() -> OpenApiRouter<WebState> {
    OpenApiRouter::new().routes(routes!(best))
}

/// Filters and pagination for the chart leaderboard.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ChartHotlapQuery {
    /// Column to sort by; defaults to rank. Driver uses case-insensitive display name.
    #[serde(default = "rank_column")]
    #[param(inline)]
    column: HotlapListColumn,
    /// Sort direction; defaults to asc. Equal values retain chart rank order.
    #[serde(default)]
    #[param(inline)]
    order: Ordering,
    /// ISO 3166-1 alpha-2 player country.
    country: Option<String>,
    /// Controller: wheel, mouse, keyboard, or keyboard_stabilised.
    controller: Option<String>,
    /// Wind strength: none, weak, or strong.
    wind: Option<lfsplanet_hotlaps::models::hotlap::HotlapWind>,
    /// Require manual clutch (`true`) or auto-clutch (`false`).
    manual_clutch: Option<bool>,
    /// Require H-pattern/manual shifter (`true`) or non-shifter (`false`).
    manual_shifter: Option<bool>,
    /// Require automatic gears (`true`) or manual gear shifts (`false`).
    automatic_gears: Option<bool>,
    /// Require brake help (`true`) or no brake help (`false`).
    brake_help: Option<bool>,
    /// Require ABS enabled (`true`) or disabled (`false`).
    abs_enabled: Option<bool>,
}

fn rank_column() -> HotlapListColumn {
    HotlapListColumn::Rank
}

/// Composite identity of one hotlap chart.
#[derive(Debug, Deserialize)]
pub(crate) struct HotlapChartPath {
    era: String,
    track: String,
    vehicle: String,
}

/// Page-paginated representation of one hotlap chart.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct HotlapChartResponse {
    chart: Chart,
    /// Current chart leader, independent of leaderboard filters, sorting and pagination.
    /// Null when the chart has no ranked valid laps.
    #[schema(required)]
    world_record: Option<Hotlap>,
    #[serde(flatten)]
    page: PaginatedResponse<Hotlap>,
    /// Rankings that include this combination
    contributes_to: Vec<RankingContribution>,
}

#[utoipa::path(
    get,
    path = "/api/v1/eras/{era}/charts/{track}/{vehicle}",
    tag = "charts",
    params(
        ("era" = String, Path, description = "Target era identifier"),
        ("track" = String, Path, description = "Canonical track configuration code"),
        ("vehicle" = String, Path, description = "Canonical vehicle code"),
        ChartHotlapQuery,
        PaginationQuery,
    ),
    responses(
        (status = 200, description = "Hotlap chart with the fastest valid lap per player", body = HotlapChartResponse),
        (status = 400, description = "Invalid optional filter or pagination value", body = ErrorResponse),
        (status = 404, description = "Era or chart not found", body = ErrorResponse)
    )
)]
pub(crate) async fn best(
    Path(path): Path<HotlapChartPath>,
    Query(query): Query<ChartHotlapQuery>,
    Query(pagination): Query<PaginationQuery>,
    State(state): State<WebState>,
) -> Result<Json<HotlapChartResponse>, ApiError> {
    let era = extract::resolve_era(&state.database, &path.era).await?;
    let chart = lfsplanet_hotlaps::models::Chart::find_combination(
        &state.database,
        era.id,
        &path.track.to_ascii_uppercase(),
        &path.vehicle.to_ascii_uppercase(),
    )
    .await?
    .ok_or_else(|| ApiError::not_found("chart_not_found", "Chart"))?;
    let chart_response = Chart::load_one(&state.database, &era, &chart).await?;
    let mut filters = HotlapListFilters::for_chart(&chart);
    filters.country = country_filter(query.country.as_deref())?;
    filters.controller = controller_filter(query.controller.as_deref())?;
    filters.wind = query.wind;
    filters.manual_clutch = query.manual_clutch;
    filters.manual_shifter = query.manual_shifter;
    filters.automatic_gears = query.automatic_gears;
    filters.brake_help = query.brake_help;
    filters.abs_enabled = query.abs_enabled;
    let page = HotlapModel::list(
        &state.database,
        filters,
        HotlapListPage {
            column: query.column,
            order: query.order,
            offset: pagination.offset()?,
            limit: pagination.per_page,
        },
    )
    .await
    .map_err(crate::web::v1::hotlaps::response::hotlap_list_error)?;
    let record_page = HotlapModel::list(
        &state.database,
        HotlapListFilters {
            rank: Some(1),
            ..HotlapListFilters::for_chart(&chart)
        },
        HotlapListPage {
            column: HotlapListColumn::Rank,
            order: Ordering::Asc,
            offset: 0,
            limit: 1,
        },
    )
    .await
    .map_err(crate::web::v1::hotlaps::response::hotlap_list_error)?;
    let contributes_to = page
        .chart_contributions
        .as_ref()
        .map_or_default(|contributions| contributions.iter().cloned().map(Into::into).collect());
    let attachments = crate::web::v1::hotlaps::load_for_hotlaps(
        &state.database,
        page.entries
            .iter()
            .chain(&record_page.entries)
            .map(|entry| &entry.hotlap),
    )
    .await?;
    Ok(Json(HotlapChartResponse {
        chart: chart_response,
        world_record: list_response(
            record_page,
            &PaginationQuery {
                page: 1,
                per_page: 1,
            },
            None,
            &attachments,
        )
        .items
        .pop(),
        contributes_to,
        page: list_response(page, &pagination, None, &attachments),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
    #[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
    async fn world_record_is_independent_of_the_leaderboard_query(
        pool: sqlx::PgPool,
    ) -> anyhow::Result<()> {
        use sea_orm::EntityTrait;

        sqlx::raw_sql(lfsplanet_hotlaps::test_support::FIXTURE_SQL)
            .execute(&pool)
            .await?;
        let database = sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(pool);
        let original = lfsplanet_hotlaps::models::hotlap::Entity::find()
            .one(&database)
            .await?
            .unwrap();
        let state = WebState::for_tests(database);
        // Pending uploads do not provide a world record.
        let load = |search: &str| {
            best(
                Path(HotlapChartPath {
                    era: "2026-09-23".into(),
                    track: "BL1".into(),
                    vehicle: "XFG".into(),
                }),
                Query(serde_urlencoded::from_str::<ChartHotlapQuery>(search).unwrap()),
                Query(serde_urlencoded::from_str::<PaginationQuery>(search).unwrap()),
                State(state.clone()),
            )
        };
        assert!(load("").await?.0.world_record.is_none());
        HotlapModel::validate_owned_for_testing(&state.database, original.id, original.player_id)
            .await?
            .unwrap();
        for search in [
            "",
            "column=driver&order=desc",
            "page=2&per_page=1",
            "controller=mouse",
            "country=GB&controller=mouse&column=lap_time&order=desc&page=2",
        ] {
            let Json(response) = load(search).await?;
            if search.contains("page=2") || search.contains("controller=mouse") {
                assert!(response.page.items.is_empty(), "{search}");
            }
            let record = response.world_record.unwrap();
            assert_eq!(record.id, original.id, "{search}");
            assert_eq!(record.lap_time_ms, original.lap_time_ms);
            assert_eq!(record.position, Some(1));
            assert_eq!(
                record.distance_to_world_record_ms,
                Some(lfsplanet_core::milliseconds::Milliseconds::ZERO)
            );
            assert!(record.distance_to_benchmark_ms.is_some());
            assert!(record.spr.is_some());
            assert!(record.contributes_to.is_some());
            assert!(record.submission.is_none());
            let json = serde_json::to_value(record)?;
            assert_eq!(json["player"]["lfs_username"], "worker-test");
            assert!(json["player"]["badges"].is_array());
        }
        HotlapModel::delete_owned(&state.database, original.id, original.player_id)
            .await?
            .unwrap();
        assert!(load("").await?.0.world_record.is_none());
        Ok(())
    }
}
