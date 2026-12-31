//! Filtered, ordered hotlap activity and the caller's submissions.

use super::{
    query::{controller_filter, country_filter},
    response::{Hotlap, list_response},
};
use crate::web::{
    ApiError, ErrorResponse, PaginatedResponse, PaginationQuery, WebState,
    extractors::AuthenticatedPlayer,
};
use axum::{
    Json,
    extract::{Query, State},
    http::StatusCode,
};
use insim_core::{track::Track, vehicle::Vehicle};
use lfsplanet_core::ordering::Ordering;
use lfsplanet_hotlaps::models::{
    Hotlap as HotlapModel,
    hotlap::{HotlapListColumn, HotlapListFilters, HotlapListPage, HotlapState, HotlapWind},
};
use lfsplanet_lfs_net_api::{Drivetrain, VehicleClass};

use serde::Deserialize;
use utoipa::{IntoParams, ToSchema};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum HotlapListState {
    All,
    Unpublished,
    Pending,
    Valid,
    Invalid,
}

impl HotlapListState {
    fn state(self) -> Option<HotlapState> {
        match self {
            Self::All | Self::Unpublished => None,
            Self::Pending => Some(HotlapState::Pending),
            Self::Valid => Some(HotlapState::Valid),
            Self::Invalid => Some(HotlapState::Invalid),
        }
    }
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct HotlapQuery {
    /// Defaults to valid publicly, all with mine=true. Non-valid selections are caller-only.
    #[param(inline)]
    state: Option<HotlapListState>,
    /// Public era slug.
    era_id: Option<String>,
    /// Stable LFS account name (case-insensitive exact match).
    lfs_username: Option<String>,
    /// LFS track configuration code, for example BL1 or SO4R.
    #[param(value_type = Option<String>)]
    track: Option<Track>,
    /// Filter to drag strips (`true`) or circuits (`false`).
    is_drag: Option<bool>,
    /// Standard vehicle code or six-digit hexadecimal mod identifier.
    #[serde(default, deserialize_with = "deserialize_vehicle")]
    #[param(value_type = Option<String>)]
    vehicle: Option<Vehicle>,
    /// Filter by vehicle class (`saloon_car`, `gt`, `formula`, etc.).
    class: Option<VehicleClass>,
    /// Filter by vehicle drivetrain (`rear_wheel_drive`, `front_wheel_drive`, `all_wheel_drive`, `none`).
    drive: Option<Drivetrain>,
    /// Only current ranked chart personal bests; defaults to false.
    #[serde(default)]
    ranked_only: bool,
    /// Keep only each driver's single fastest qualifying run within the filtered set.
    #[serde(default)]
    best_per_player: bool,
    /// Only ranked chart personal bests at this position or better.
    rank: Option<i64>,
    /// Minimum lap/elapsed time in milliseconds (inclusive).
    #[param(minimum = 0)]
    min_time_ms: Option<i64>,
    /// Maximum lap/elapsed time in milliseconds (exclusive).
    #[param(minimum = 1)]
    max_time_ms: Option<i64>,
    /// ISO 3166-1 alpha-2 player country.
    country: Option<String>,
    /// Controller: wheel, mouse, keyboard, or keyboard_stabilised.
    controller: Option<String>,
    /// Wind strength: none, weak, or strong.
    wind: Option<HotlapWind>,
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
    /// Only the caller's uploaded replays (requires authentication), including management details.
    #[serde(default)]
    mine: bool,
    /// Inclusive submission date in RFC 3339 format, with a UTC offset.
    submitted_from: Option<String>,
    /// Exclusive submission date in RFC 3339 format, with a UTC offset.
    submitted_before: Option<String>,
    /// Defaults to submitted. Ties use chart rank ascending; unranked ties sort last.
    #[serde(default)]
    #[param(inline)]
    column: HotlapListColumn,
    /// Defaults to desc.
    #[serde(default = "descending")]
    #[param(inline)]
    order: Ordering,
}

fn deserialize_vehicle<'de, D>(deserializer: D) -> Result<Option<Vehicle>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Option::<Vehicle>::deserialize(deserializer)?
        .map(|vehicle| {
            if vehicle == Vehicle::Unknown {
                Err(serde::de::Error::custom(
                    "identifier cannot participate in a ranked hotlap",
                ))
            } else {
                Ok(vehicle)
            }
        })
        .transpose()
}

fn descending() -> Ordering {
    Ordering::Desc
}

impl HotlapQuery {
    pub(crate) fn filters(
        &self,
        viewer_id: Option<i64>,
    ) -> Result<HotlapListFilters<'_>, ApiError> {
        let (state, owner) = self.scope(viewer_id)?;
        let invalid = || {
            ApiError::new(
                StatusCode::BAD_REQUEST,
                "invalid_submission_range",
                "Use RFC 3339 submission dates with submitted_before later than submitted_from",
            )
        };
        let parse = |value: Option<&str>| {
            value
                .map(|value| {
                    time::OffsetDateTime::parse(
                        value,
                        &time::format_description::well_known::Rfc3339,
                    )
                })
                .transpose()
                .map_err(|_| invalid())
        };
        let submitted_from = parse(self.submitted_from.as_deref())?;
        let submitted_before = parse(self.submitted_before.as_deref())?;
        if submitted_from
            .zip(submitted_before)
            .is_some_and(|(from, before)| before <= from)
        {
            return Err(invalid());
        }
        if self.min_time_ms.is_some_and(|value| value < 0)
            || self.max_time_ms.is_some_and(|value| value <= 0)
            || self
                .min_time_ms
                .zip(self.max_time_ms)
                .is_some_and(|(min, max)| max <= min)
        {
            return Err(ApiError::new(
                StatusCode::BAD_REQUEST,
                "invalid_time_range",
                "Use non-negative millisecond bounds with max_time_ms greater than min_time_ms",
            ));
        }
        Ok(HotlapListFilters {
            submitted_from,
            submitted_before,
            state: state.state(),
            unpublished: state == HotlapListState::Unpublished,
            owner,
            lfs_username: self.lfs_username.as_deref(),
            track: self.track,
            is_drag: self.is_drag,
            vehicle: self.vehicle,
            vehicle_class: self.class,
            drive: self.drive,
            ranked_only: self.ranked_only,
            best_per_player: self.best_per_player,
            rank: self.rank,
            min_time_ms: self.min_time_ms,
            max_time_ms: self.max_time_ms,
            country: country_filter(self.country.as_deref())?,
            controller: controller_filter(self.controller.as_deref())?,
            wind: self.wind,
            manual_clutch: self.manual_clutch,
            manual_shifter: self.manual_shifter,
            automatic_gears: self.automatic_gears,
            brake_help: self.brake_help,
            abs_enabled: self.abs_enabled,
            ..HotlapListFilters::default()
        })
    }

    fn scope(&self, viewer_id: Option<i64>) -> Result<(HotlapListState, Option<i64>), ApiError> {
        let state = self.state.unwrap_or(if self.mine {
            HotlapListState::All
        } else {
            HotlapListState::Valid
        });
        let owner = if self.mine || state != HotlapListState::Valid {
            Some(viewer_id.ok_or_else(|| {
                ApiError::new(
                    StatusCode::UNAUTHORIZED,
                    "authentication_required",
                    "Sign in to view your uploads.",
                )
            })?)
        } else {
            None
        };
        Ok((state, owner))
    }
}

#[utoipa::path(
    get,
    path = "/api/v1/hotlaps",
    operation_id = "list_hotlaps",
    tag = "hotlaps",
    security((), ("cookie_session" = []), ("personal_access_token" = [])),
    params(
        HotlapQuery,
        PaginationQuery
    ),
    responses(
        (status = 200, description = "Filtered hotlaps in requested order; defaults to newest first", body = PaginatedResponse<Hotlap>),
        (status = 400, description = "Invalid filter or pagination", body = ErrorResponse),
        (status = 401, description = "Authentication required or invalid credentials", body = ErrorResponse)
    )
)]
pub(crate) async fn list(
    Query(query): Query<HotlapQuery>,
    Query(pagination): Query<PaginationQuery>,
    State(state): State<WebState>,
    viewer: Option<AuthenticatedPlayer>,
) -> Result<Json<PaginatedResponse<Hotlap>>, ApiError> {
    let viewer = viewer.map(|AuthenticatedPlayer(viewer)| viewer);
    let offset = pagination.offset()?;
    let viewer_id = viewer.as_ref().map(|player| player.id);
    let mut filters = query.filters(viewer_id)?;
    if let Some(era_slug) = &query.era_id {
        filters.era_id = Some(
            crate::web::extractors::resolve_era(&state.database, era_slug)
                .await?
                .id,
        );
    }
    let page = HotlapModel::list(
        &state.database,
        filters,
        HotlapListPage {
            column: query.column,
            order: query.order,
            offset,
            limit: pagination.per_page,
        },
    )
    .await
    .map_err(super::response::hotlap_list_error)?;
    let attachments = crate::web::v1::hotlaps::load_for_hotlaps(
        &state.database,
        page.entries.iter().map(|entry| &entry.hotlap),
    )
    .await?;
    Ok(Json(list_response(
        page,
        &pagination,
        query.mine.then_some(viewer_id).flatten(),
        &attachments,
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(search: &str) -> HotlapQuery {
        serde_urlencoded::from_str(search).unwrap()
    }

    #[test]
    fn submission_ranges_reject_invalid_and_empty_bounds() {
        for search in [
            "submitted_from=not-a-date",
            "submitted_before=2024-02-30T00:00:00Z",
            "submitted_from=2024-02-01T00:00:00Z&submitted_before=2024-02-01T00:00:00Z",
            "submitted_from=2024-03-01T00:00:00Z&submitted_before=2024-02-01T00:00:00Z",
        ] {
            assert!(query(search).filters(None).is_err(), "{search}");
        }
        assert!(
            query("submitted_before=2024-03-01T00:00:00Z")
                .filters(None)
                .is_ok()
        );
        assert!(
            query("submitted_from=2024-03-01T00:00:00Z")
                .filters(None)
                .is_ok()
        );
    }

    #[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
    #[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
    async fn submission_dates_filter_items_and_pagination_totals(
        pool: sqlx::PgPool,
    ) -> anyhow::Result<()> {
        sqlx::raw_sql(lfsplanet_hotlaps::test_support::FIXTURE_SQL)
            .execute(&pool)
            .await?;
        sqlx::raw_sql(r"
            UPDATE hotlap SET state = 'valid', hlvc_result_code = 1, finished_at = now(), created_at = '2024-02-01T00:00:00Z';
            INSERT INTO hotlap (
                player_id, era_id, chart_id, track, vehicle, raw_vehicle_name, lap_time_ms,
                split_1_ms, split_2_ms, split_3_ms, split_4_ms, source, fingerprint,
                steering, abs_enabled, player_flags, game_version, state, created_at
            ) SELECT player_id, era_id, chart_id, track, vehicle, raw_vehicle_name, lap_time_ms,
                split_1_ms, split_2_ms, split_3_ms, split_4_ms, 'demo', 'demo:dates:' || dates.id,
                steering, abs_enabled, player_flags, game_version, 'valid', dates.submitted::timestamptz
            FROM hotlap CROSS JOIN (VALUES (2, '2024-02-02T12:00:00Z'), (3, '2024-02-03T00:00:00Z')) dates(id, submitted);
        ").execute(&pool).await?;
        let state = WebState::for_tests(sea_orm::SqlxPostgresConnector::from_sqlx_postgres_pool(
            pool,
        ));
        let app = crate::web::test_router(state);
        for (page, expected) in [(1, "2024-02-02T12:00:00Z"), (2, "2024-02-01T00:00:00Z")] {
            let (status, result) = crate::web::get_json(
                &app,
                &format!("/api/v1/hotlaps?era_id=2026-09-23&submitted_from=2024-02-01T00:00:00Z&submitted_before=2024-02-03T00:00:00Z&per_page=1&page={page}"),
            )
            .await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(result["pagination"]["total_items"], 2);
            assert_eq!(result["items"].as_array().unwrap().len(), 1);
            assert_eq!(result["items"][0]["created_at"], expected);
        }
        Ok(())
    }

    #[test]
    fn time_ranges_reject_invalid_and_empty_bounds() {
        for search in [
            "min_time_ms=-1",
            "max_time_ms=0",
            "max_time_ms=-100",
            "min_time_ms=10000&max_time_ms=10000",
            "min_time_ms=11000&max_time_ms=10000",
        ] {
            assert!(query(search).filters(None).is_err(), "{search}");
        }
        for search in [
            "max_time_ms=9000",
            "min_time_ms=9000&max_time_ms=10000",
            "min_time_ms=0&max_time_ms=10000",
            "best_per_player=true&class=gt&drive=front_wheel_drive&manual_clutch=true&wind=none",
        ] {
            assert!(query(search).filters(None).is_ok(), "{search}");
        }
    }

    #[test]
    fn public_defaults_and_private_scopes() {
        let public = query("");
        assert_eq!(public.column, HotlapListColumn::Submitted);
        assert_eq!(public.order, Ordering::Desc);
        assert_eq!(public.scope(None).unwrap(), (HotlapListState::Valid, None));
        assert_eq!(
            public.scope(Some(7)).unwrap(),
            (HotlapListState::Valid, None)
        );
        assert_eq!(
            query("mine=true").scope(Some(7)).unwrap(),
            (HotlapListState::All, Some(7))
        );
        assert_eq!(
            query("mine=true&state=valid").scope(Some(7)).unwrap(),
            (HotlapListState::Valid, Some(7))
        );
        for search in [
            "mine=true",
            "mine=true&state=valid",
            "state=all",
            "state=unpublished",
            "state=pending",
            "state=invalid",
        ] {
            assert!(query(search).scope(None).is_err(), "{search}");
            assert_eq!(query(search).scope(Some(7)).unwrap().1, Some(7));
        }
    }
}
