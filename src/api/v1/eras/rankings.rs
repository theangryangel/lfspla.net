//! Rankings offered by an era, and their standings.

use lfsplanet_core::milliseconds::Milliseconds;

use super::response::Chart;
use crate::api::v1::hotlaps::response::Hotlap;
use crate::api::{
    ApiError, ApiState, ErrorResponse, ListResponse, extractors as extract,
    extractors::AuthenticatedPlayer, v1::PlayerSummary,
};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use lfsplanet_core::models::badge::PlayerBadge;
use lfsplanet_hotlaps::models::{
    chart::BestHotlap,
    ranking::{self, RankingFilter, RankingRules},
};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, QueryOrder};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

/// A ranking offered by an era.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct RankingSummary {
    id: String,
    title: String,
    description: String,
    discipline: lfsplanet_hotlaps::hotlap_discipline::HotLapDiscipline,
    /// Present only for authenticated requests to the rankings collection.
    #[schema(required)]
    my_progress: Option<RankingProgressResponse>,
}

impl From<lfsplanet_hotlaps::models::Ranking> for RankingSummary {
    fn from(ranking: lfsplanet_hotlaps::models::Ranking) -> Self {
        Self {
            id: ranking.slug.to_string(),
            title: ranking.title,
            description: ranking.description,
            discipline: ranking.discipline,
            my_progress: None,
        }
    }
}

/// One required track and vehicle combination in a ranking.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct RankingChart {
    chart: Chart,
    /// The signed-in player's fastest validated lap for this combination.
    #[schema(required)]
    my_hotlap: Option<Hotlap>,
}

impl RankingChart {
    fn new(chart: Chart, my_hotlap: Option<Hotlap>) -> Self {
        Self { chart, my_hotlap }
    }
}

/// Completion of the required charts by the signed-in player.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct RankingProgressResponse {
    total_charts: usize,
    completed_charts: usize,
}

impl RankingProgressResponse {
    fn new(total_charts: i64, completed_charts: i64) -> Self {
        Self {
            total_charts: usize::try_from(total_charts).unwrap_or(usize::MAX),
            completed_charts: usize::try_from(completed_charts).unwrap_or(usize::MAX),
        }
    }
}

/// Complete metadata for one configured ranking instance.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct RankingDetailResponse {
    #[serde(flatten)]
    ranking: RankingSummary,
    rules: RankingRules,
    charts: Vec<RankingChart>,
}

/// One row in a personal benchmark-handicap ranking.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct PersonalRankingEntryResponse {
    position: i64,
    player: PlayerSummary,
    completed_charts: i64,
    total_charts: usize,
    /// Sum of lap time minus the configured benchmark for each chart.
    handicap_ms: Milliseconds,
    badges: Vec<PlayerBadge>,
}

/// Standings for one configured ranking instance, with a typed entry collection.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct RankingStandings<T> {
    id: String,
    title: String,
    total_charts: usize,
    entries: Vec<T>,
}

/// One row in a national points ranking.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct NationRankingEntryResponse {
    position: i64,
    country_code: String,
    points: i64,
    handicap_ms: Milliseconds,
    contributing_laps: i64,
    contributing_charts: i64,
}

/// One row in a team points ranking, using current active team membership.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct TeamRankingEntryResponse {
    position: i64,
    team: crate::api::v1::teams::TeamSummary,
    points: i64,
    handicap_ms: Milliseconds,
    contributing_laps: i64,
    contributing_charts: i64,
}

/// A player's contribution to a country's score in one ranking.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct NationContributionResponse {
    player: PlayerSummary,
    points: i64,
    contributing_charts: i64,
    handicap_ms: Milliseconds,
}

impl From<ranking::NationContribution> for NationContributionResponse {
    fn from(contribution: ranking::NationContribution) -> Self {
        Self {
            player: contribution.player.into(),
            points: contribution.points,
            contributing_charts: contribution.contributing_charts,
            handicap_ms: contribution.handicap_ms,
        }
    }
}

/// Builds era-scoped ranking routes.
pub(super) fn router() -> OpenApiRouter<ApiState> {
    OpenApiRouter::new()
        .routes(routes!(list))
        .routes(routes!(detail))
        .routes(routes!(players))
        .routes(routes!(nations))
        .routes(routes!(teams))
        .routes(routes!(nation_contributions))
}

/// Optional discipline scope for a ranking collection.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct RankingSearchQuery {
    discipline: Option<lfsplanet_hotlaps::hotlap_discipline::HotLapDiscipline>,
}

#[utoipa::path(
    get,
    path = "/api/v1/eras/{era}/rankings",
    operation_id = "list_era_rankings",
    tag = "ranking",
    params(("era" = String, Path, description = "Era slug"), RankingSearchQuery),
    responses(
        (status = 200, description = "Rankings configured for the era", body = ListResponse<RankingSummary>),
        (status = 404, description = "Era was not found", body = ErrorResponse)
    )
)]
pub(crate) async fn list(
    extract::Era(era): extract::Era,
    player: Option<AuthenticatedPlayer>,
    State(state): State<ApiState>,
    Query(query): Query<RankingSearchQuery>,
) -> Result<Json<ListResponse<RankingSummary>>, ApiError> {
    let player = player.map(|AuthenticatedPlayer(player)| player);
    let mut rankings = ranking::Entity::find().in_era(era.id);
    if let Some(discipline) = query.discipline {
        rankings = rankings.filter(ranking::Column::Discipline.eq(discipline));
    }
    let rankings = rankings
        .order_by_asc(ranking::Column::Position)
        .all(&state.database)
        .await
        .map_err(ApiError::database)?;
    let authenticated = player.is_some();
    let progress_by_ranking = match player {
        Some(player) => era
            .list_ranking_progresses(&state.database, player.id)
            .await
            .map_err(ApiError::database)?
            .into_iter()
            .map(|progress| {
                (
                    progress.ranking_id,
                    RankingProgressResponse::new(progress.total_charts, progress.completed_charts),
                )
            })
            .collect::<std::collections::HashMap<_, _>>(),
        None => std::collections::HashMap::new(),
    };
    Ok(Json(ListResponse::from(
        rankings
            .into_iter()
            .map(|ranking| RankingSummary {
                my_progress: authenticated.then(|| {
                    progress_by_ranking
                        .get(&ranking.id)
                        .cloned()
                        .unwrap_or_else(|| RankingProgressResponse::new(0, 0))
                }),
                ..ranking.into()
            })
            .collect::<Vec<_>>(),
    )))
}

#[utoipa::path(
    get,
    path = "/api/v1/eras/{era}/rankings/{ranking}",
    operation_id = "get_era_ranking",
    tag = "ranking",
    params(
        ("era" = String, Path, description = "Target era identifier"),
        ("ranking" = String, Path, description = "Ranking identifier")
    ),
    responses(
        (status = 200, description = "Ranking rules and required charts", body = RankingDetailResponse),
        (status = 404, description = "Era or ranking not found", body = ErrorResponse)
    )
)]
pub(crate) async fn detail(
    Path((era_id, ranking_id)): Path<(String, String)>,
    player: Option<AuthenticatedPlayer>,
    State(state): State<ApiState>,
) -> Result<Json<RankingDetailResponse>, ApiError> {
    let player = player.map(|AuthenticatedPlayer(player)| player);
    let era = extract::resolve_era(&state.database, &era_id).await?;
    let ranking = ranking::RankingWithCharts::find(&state.database, era.id, &ranking_id)
        .await
        .map_err(ApiError::database)?
        .ok_or_else(|| ApiError::not_found("ranking_not_found", "Ranking"))?;
    let rules = ranking.definition.rules();
    let (mut personal_bests, completed_charts) = match player.as_ref() {
        Some(player) => {
            let personal_bests = ranking
                .definition
                .list_personal_chart_bests(&state.database, player)
                .await
                .map_err(ApiError::database)?;
            let completed_charts = personal_bests.len();
            let badges = era
                .list_badges_for_players(&state.database, [player.id])
                .await
                .map_err(ApiError::database)?
                .remove(&player.id)
                .unwrap_or_default();
            let attachments = crate::api::v1::attachments::load(
                &state.database,
                personal_bests.iter().flat_map(|best| {
                    [best.hotlap.spr_attachment_id, best.hotlap.raf_attachment_id]
                        .into_iter()
                        .flatten()
                }),
            )
            .await?;
            let personal_bests = personal_bests
                .into_iter()
                .map(|best| {
                    let key = best.hotlap.chart_id;
                    let response = Hotlap::from_best(
                        BestHotlap {
                            position: best.position,
                            hotlap: best.hotlap,
                            player: player.clone(),
                            distance_to_benchmark_ms: best.distance_to_benchmark_ms,
                            distance_to_world_record_ms: best.distance_to_world_record_ms,
                        },
                        badges.clone(),
                        &era,
                        &attachments,
                    );
                    (key, response)
                })
                .collect::<std::collections::HashMap<_, _>>();
            (personal_bests, completed_charts)
        }
        None => (std::collections::HashMap::new(), 0),
    };

    let chart_responses = Chart::load(&state.database, &era, &ranking.charts).await?;

    Ok(Json(RankingDetailResponse {
        ranking: RankingSummary {
            id: ranking.definition.slug.to_string(),
            title: ranking.definition.title,
            description: ranking.definition.description,
            discipline: ranking.definition.discipline,
            my_progress: player.map(|_| RankingProgressResponse {
                total_charts: ranking.charts.len(),
                completed_charts,
            }),
        },
        rules,
        charts: ranking
            .charts
            .iter()
            .zip(chart_responses)
            .map(|(chart, response)| RankingChart::new(response, personal_bests.remove(&chart.id)))
            .collect(),
    }))
}

#[utoipa::path(
    get,
    path = "/api/v1/eras/{era}/rankings/{ranking}/players",
    tag = "ranking",
    params(
        ("era" = String, Path, description = "Target era identifier"),
        ("ranking" = String, Path, description = "Ranking identifier")
    ),
    responses(
        (status = 200, description = "Personal ranking standings", body = RankingStandings<PersonalRankingEntryResponse>),
        (status = 404, description = "Era or ranking not found", body = ErrorResponse),
        (status = 409, description = "Ranking chart selection is not configured", body = ErrorResponse)
    )
)]
pub(crate) async fn players(
    Path((era_id, ranking_id)): Path<(String, String)>,
    State(state): State<ApiState>,
) -> Result<Json<RankingStandings<PersonalRankingEntryResponse>>, ApiError> {
    let era = extract::resolve_era(&state.database, &era_id).await?;
    let ranking = lfsplanet_hotlaps::models::Ranking::find(&state.database, era.id, &ranking_id)
        .await
        .map_err(ApiError::database)?
        .ok_or_else(|| ApiError::not_found("ranking_not_found", "Ranking"))?;
    let total_charts = ranking
        .chart_count(&state.database)
        .await
        .map_err(ApiError::database)?;
    if total_charts == 0 {
        return Err(ranking_not_configured());
    }
    let rows = ranking
        .personal(&state.database)
        .await
        .map_err(ApiError::database)?;

    Ok(Json(RankingStandings {
        id: ranking.slug.to_string(),
        title: ranking.title,
        total_charts,
        entries: rows
            .into_iter()
            .map(|standing| {
                let row = standing.row;
                PersonalRankingEntryResponse {
                    position: row.position,
                    player: PlayerSummary {
                        id: row.player_id,
                        lfs_username: row.lfs_username,
                        display_name: row.display_name,
                        country_code: row.country_code.map(|code| code.as_str().to_owned()),
                        flag_code: row.flag_code.map(|code| code.as_str().to_owned()),
                    },
                    completed_charts: row.completed_charts,
                    total_charts,
                    handicap_ms: row.handicap_ms,
                    badges: standing.badges,
                }
            })
            .collect(),
    }))
}

#[utoipa::path(
    get,
    path = "/api/v1/eras/{era}/rankings/{ranking}/nations",
    tag = "ranking",
    params(
        ("era" = String, Path, description = "Target era identifier"),
        ("ranking" = String, Path, description = "Ranking identifier")
    ),
    responses(
        (status = 200, description = "National ranking standings", body = RankingStandings<NationRankingEntryResponse>),
        (status = 404, description = "Era or ranking not found", body = ErrorResponse),
        (status = 409, description = "Ranking chart selection is not configured", body = ErrorResponse)
    )
)]
pub(crate) async fn nations(
    Path((era_id, ranking_id)): Path<(String, String)>,
    State(state): State<ApiState>,
) -> Result<Json<RankingStandings<NationRankingEntryResponse>>, ApiError> {
    let era = extract::resolve_era(&state.database, &era_id).await?;
    let ranking = lfsplanet_hotlaps::models::Ranking::find(&state.database, era.id, &ranking_id)
        .await
        .map_err(ApiError::database)?
        .ok_or_else(|| ApiError::not_found("ranking_not_found", "Ranking"))?;
    let total_charts = ranking
        .chart_count(&state.database)
        .await
        .map_err(ApiError::database)?;
    if total_charts == 0 {
        return Err(ranking_not_configured());
    }

    let rows = ranking
        .nations(&state.database)
        .await
        .map_err(ApiError::database)?;

    Ok(Json(RankingStandings {
        id: ranking.slug.to_string(),
        title: ranking.title,
        total_charts,
        entries: rows
            .into_iter()
            .map(|row| NationRankingEntryResponse {
                position: row.position,
                country_code: row.country_code.as_str().to_owned(),
                points: row.points,
                handicap_ms: row.handicap_ms,
                contributing_laps: row.contributing_laps,
                contributing_charts: row.contributing_charts,
            })
            .collect(),
    }))
}

#[utoipa::path(
    get,
    path = "/api/v1/eras/{era}/rankings/{ranking}/teams",
    tag = "ranking",
    params(
        ("era" = String, Path, description = "Target era identifier"),
        ("ranking" = String, Path, description = "Ranking identifier")
    ),
    responses(
        (status = 200, description = "Team ranking standings", body = RankingStandings<TeamRankingEntryResponse>),
        (status = 404, description = "Era or ranking not found", body = ErrorResponse),
        (status = 409, description = "Ranking chart selection is not configured", body = ErrorResponse)
    )
)]
pub(crate) async fn teams(
    Path((era_id, ranking_id)): Path<(String, String)>,
    State(state): State<ApiState>,
) -> Result<Json<RankingStandings<TeamRankingEntryResponse>>, ApiError> {
    let era = extract::resolve_era(&state.database, &era_id).await?;
    let ranking = lfsplanet_hotlaps::models::Ranking::find(&state.database, era.id, &ranking_id)
        .await
        .map_err(ApiError::database)?
        .ok_or_else(|| ApiError::not_found("ranking_not_found", "Ranking"))?;
    let total_charts = ranking
        .chart_count(&state.database)
        .await
        .map_err(ApiError::database)?;
    if total_charts == 0 {
        return Err(ranking_not_configured());
    }

    let rows = ranking
        .teams(&state.database)
        .await
        .map_err(ApiError::database)?;

    let mut teams = crate::api::v1::teams::TeamSummary::load_by_ids(
        &state.database,
        rows.iter().map(|row| row.team_id),
    )
    .await?;

    Ok(Json(RankingStandings {
        id: ranking.slug.to_string(),
        title: ranking.title,
        total_charts,
        entries: rows
            .into_iter()
            .filter_map(|row| {
                Some(TeamRankingEntryResponse {
                    position: row.position,
                    team: teams.remove(&row.team_id)?,
                    points: row.points,
                    handicap_ms: row.handicap_ms,
                    contributing_laps: row.contributing_laps,
                    contributing_charts: row.contributing_charts,
                })
            })
            .collect(),
    }))
}

fn ranking_not_configured() -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        "ranking_not_configured",
        "Ranking chart selection is not configured",
    )
}

#[utoipa::path(
    get,
    path = "/api/v1/eras/{era}/rankings/{ranking}/nations/{country}/contributors",
    tag = "ranking",
    params(
        ("era" = String, Path, description = "Era slug"),
        ("ranking" = String, Path, description = "Ranking slug"),
        ("country" = String, Path, description = "Country code")
    ),
    responses(
        (status = 200, description = "Scoring contributions by player", body = ListResponse<NationContributionResponse>),
        (status = 404, description = "Era or ranking not found", body = ErrorResponse),
        (status = 409, description = "Ranking chart selection is not configured", body = ErrorResponse)
    )
)]
pub(crate) async fn nation_contributions(
    Path((era_id, ranking_id, country)): Path<(String, String, String)>,
    State(state): State<ApiState>,
) -> Result<Json<ListResponse<NationContributionResponse>>, ApiError> {
    let era = extract::resolve_era(&state.database, &era_id).await?;
    let ranking = lfsplanet_hotlaps::models::Ranking::find(&state.database, era.id, &ranking_id)
        .await
        .map_err(ApiError::database)?
        .ok_or_else(|| ApiError::not_found("ranking_not_found", "Ranking"))?;
    let total_charts = ranking
        .chart_count(&state.database)
        .await
        .map_err(ApiError::database)?;
    if total_charts == 0 {
        return Err(ranking_not_configured());
    }
    let rows = ranking
        .list_nation_contributions(&state.database, &country.to_ascii_uppercase())
        .await
        .map_err(ApiError::database)?;
    Ok(Json(ListResponse::from(
        rows.into_iter()
            .map(NationContributionResponse::from)
            .collect::<Vec<_>>(),
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use tower::ServiceExt;

    async fn get(state: &ApiState, path: &str) -> (StatusCode, serde_json::Value) {
        let response = router()
            .with_state(state.clone())
            .split_for_parts()
            .0
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let body = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
        (status, serde_json::from_slice(&body).unwrap())
    }

    #[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
    #[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
    async fn team_standings_endpoint_reports_entries_and_missing_configuration(
        pool: sqlx::PgPool,
    ) -> anyhow::Result<()> {
        sqlx::raw_sql(lfsplanet_hotlaps::test_support::FIXTURE_SQL)
            .execute(&pool)
            .await?;
        let database = sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(pool.clone());
        let state = ApiState::for_tests(database.clone());
        let path = "/api/v1/eras/2026-09-23/rankings/all/teams";
        let (status, body) = get(&state, path).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["total_charts"], 1);
        assert_eq!(body["entries"], serde_json::json!([]));
        sqlx::query("INSERT INTO team (name, tag) VALUES ('Test Team', '[T]')")
            .execute(&pool)
            .await?;
        sqlx::query("INSERT INTO team_member (team_id, player_id) SELECT team.id, player.id FROM team, player WHERE team.name = 'Test Team' AND player.lfs_username = 'worker-test'")
            .execute(&pool).await?;
        let hotlap = lfsplanet_hotlaps::models::hotlap::Entity::find()
            .one(&database)
            .await?
            .unwrap();
        lfsplanet_hotlaps::models::Hotlap::validate_owned_for_testing(
            &database,
            hotlap.id,
            hotlap.player_id,
        )
        .await?;
        let (status, body) = get(&state, path).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["entries"][0]["position"], 1);
        assert_eq!(body["entries"][0]["team"]["name"], "Test Team");
        assert_eq!(body["entries"][0]["team"]["tag"], "[T]");
        assert_eq!(body["entries"][0]["team"]["member_count"], 1);
        assert_eq!(body["entries"][0]["points"], 10);
        assert_eq!(body["entries"][0]["contributing_laps"], 1);
        assert_eq!(body["entries"][0]["contributing_charts"], 1);
        assert_eq!(
            get(&state, "/api/v1/eras/2026-09-23/rankings/missing/teams")
                .await
                .0,
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            get(&state, "/api/v1/eras/missing/rankings/all/teams")
                .await
                .0,
            StatusCode::NOT_FOUND
        );
        sqlx::query("DELETE FROM ranking_chart_membership")
            .execute(&pool)
            .await?;
        let (status, body) = get(&state, path).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["error"]["code"], "ranking_not_configured");
        Ok(())
    }
}
