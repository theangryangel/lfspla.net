//! Public homepage totals and activity spotlights.
use crate::api::{ApiError, ApiState, ErrorResponse, v1::PlayerSummary};
use axum::{Json, extract::State};
use axum_response_cache::CacheLayer;
use lfsplanet_axum::{TrackLocationSummary, TrackSummary, VehicleSummary, attachments::Attachment};
use lfsplanet_core::models::team;
use lfsplanet_hotlaps::models::site_stats::SiteStats;
use lfsplanet_hotlaps_api::eras::response::Chart;
use lfsplanet_zinc::models::round;
use sea_orm::{
    ColumnTrait, ConnectionTrait, DbBackend, EntityTrait, PaginatorTrait, QueryFilter, Statement,
};
use serde::Serialize;
use std::time::Duration;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};
#[derive(Serialize, ToSchema)]
pub(crate) struct StatsResponse {
    /// All hotlaps whose validation state is valid.
    validated_hotlaps: i64,
    /// All driver accounts, including imported drivers.
    drivers: i64,
    /// Distinct track/vehicle pairs selected by rankings, deduplicated across eras.
    combinations: i64,
    /// All eras, including closed historical eras.
    eras: i64,
    /// Active teams; disbanded teams are not counted.
    teams: i64,
    /// ZINC races with results.
    zinc_races: i64,
    /// Distinct drivers who have raced in ZINC.
    zinc_racers: i64,
    /// Total ZINC points distributed across all drivers.
    zinc_points: i64,
    /// Number of validated uploads sampled, capped at 100. Includes demo laps; excludes historical imports.
    spotlight_uploads: i64,
    /// Ordered, eligible homepage cards. Unsupported selections are omitted.
    spotlights: Vec<SpotlightResponse>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct SpotlightResponse {
    id: String,
    title: String,
    highlight_label: String,
    highlight_value: i64,
    /// Render the numeric highlight as a lap-time gap when true.
    milliseconds: bool,
    /// Render basis points as a percentage (100 = 1%).
    percentage: bool,
    content: SpotlightContent,
}

#[derive(Serialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum SpotlightContent {
    Driver { player: PlayerSummary },
    Combo { chart: Box<Chart> },
}

pub(super) fn router() -> OpenApiRouter<ApiState> {
    OpenApiRouter::new().routes(routes!(get_stats)).route_layer(
        // This endpoint has no parameters or personalised responses. Ignore
        // query strings so arbitrary URLs cannot grow the cache.
        CacheLayer::with_lifespan_and_keyer(
            Duration::from_hours(1),
            |request: &axum::extract::Request| request.method().clone(),
        ),
    )
}

#[utoipa::path(get, path = "/api/v1/stats", operation_id = "get_stats", tag = "stats",
    responses((status = 200, description = "Site statistics", body = StatsResponse), (status = 500, description = "Statistics could not be loaded", body = ErrorResponse)))]
pub(crate) async fn get_stats(
    State(state): State<ApiState>,
) -> Result<Json<StatsResponse>, ApiError> {
    let totals = SiteStats::load(&state.database).await?;
    let (teams, zinc_rounds, zinc_entry_totals) = tokio::try_join!(
        team::Entity::find()
            .filter(team::Column::Status.eq(team::Status::Active))
            .count(&state.database),
        round::Entity::find().count(&state.database),
        state.database.query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            "SELECT COUNT(DISTINCT player_id)::BIGINT AS racers, \
                    COALESCE(SUM(points), 0)::BIGINT AS points \
             FROM zinc_round_entry",
        )),
    )?;
    let (zinc_racers, zinc_points) = match zinc_entry_totals {
        Some(row) => (
            row.try_get::<i64>("", "racers")?,
            row.try_get::<i64>("", "points")?,
        ),
        None => (0, 0),
    };
    let locations = TrackLocationSummary::load(&state.database).await?;
    let attachment = |id: Option<sea_orm::prelude::Uuid>, filename: Option<String>| {
        id.map(|id| Attachment::new(id, filename))
    };
    let convert_combo =
        |combo: lfsplanet_hotlaps::models::site_stats::ComboSpotlight| -> Result<_, ApiError> {
            Ok(Chart::new(
                combo.era_id,
                combo.era_title,
                TrackSummary::new(
                    combo.track,
                    combo.track_name,
                    TrackLocationSummary::find(&locations, &combo.track_location)?,
                    combo.track_reverse,
                    combo.track_open_configuration,
                    combo.track_is_drag,
                    combo.track_splits.0,
                    combo.track_clubs.0,
                    attachment(
                        combo.track_image_public_id,
                        combo.track_image_original_filename,
                    ),
                    attachment(
                        combo.track_outline_public_id,
                        combo.track_outline_original_filename,
                    ),
                ),
                VehicleSummary::new(
                    combo.vehicle,
                    combo.vehicle_name,
                    combo.vehicle_license,
                    combo.vehicle_class,
                    combo.vehicle_drive,
                    attachment(
                        combo.vehicle_image_public_id,
                        combo.vehicle_image_original_filename,
                    ),
                ),
            ))
        };
    let mut spotlights = Vec::new();
    for spotlight in totals.spotlights {
        let content = if let Some(combo) = spotlight.combo {
            SpotlightContent::Combo {
                chart: Box::new(convert_combo(combo)?),
            }
        } else if let Some(driver) = spotlight.driver {
            SpotlightContent::Driver {
                player: driver.player.into(),
            }
        } else {
            continue;
        };
        spotlights.push(SpotlightResponse {
            id: spotlight.id.into(),
            title: spotlight.title.into(),
            highlight_label: spotlight.label.into(),
            highlight_value: spotlight.value,
            milliseconds: spotlight.milliseconds,
            percentage: spotlight.percentage,
            content,
        });
    }
    Ok(Json(StatsResponse {
        validated_hotlaps: totals.validated_hotlaps,
        drivers: totals.drivers,
        combinations: totals.combinations,
        eras: totals.eras,
        teams: i64::try_from(teams).unwrap_or(i64::MAX),
        zinc_races: i64::try_from(zinc_rounds).unwrap_or(i64::MAX),
        zinc_racers,
        zinc_points,
        spotlight_uploads: totals.spotlight_uploads,
        spotlights,
    }))
}
