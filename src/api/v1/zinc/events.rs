//! Public Zinc event occurrences, independent of race results.

use axum::{
    Json,
    extract::{Path, Query, State},
};
use lfsplanet_zinc::models::event::{self, EventKind, EventStatus};
use lfsplanet_zinc::models::event_result::EventResultData;
use sea_orm::{
    ColumnTrait, EntityTrait, Order, PaginatorTrait, QueryFilter, QueryOrder, QuerySelect,
    sea_query::{Expr, NullOrdering},
};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::api::{ApiError, ApiState, ErrorResponse, PaginatedResponse, PaginationQuery};

pub(super) fn router() -> OpenApiRouter<ApiState> {
    OpenApiRouter::new()
        .routes(routes!(list_events))
        .routes(routes!(get_event))
        .routes(routes!(list_results))
}

#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ZincEventQuery {
    /// Upcoming includes scheduled, active and paused events. Defaults to upcoming.
    #[param(inline)]
    view: Option<ZincEventView>,
    /// Restrict to one event format.
    kind: Option<EventKind>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ZincEventView {
    #[default]
    Upcoming,
    Past,
    All,
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ZincEventSummary {
    id: i64,
    title: String,
    /// Plain text event information and rules.
    description: String,
    kind: EventKind,
    /// Persisted lifecycle status; scheduled times do not change it automatically.
    status: EventStatus,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    scheduled_start_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required, value_type = Option<String>, format = DateTime)]
    scheduled_end_at: Option<OffsetDateTime>,
}

impl From<event::Model> for ZincEventSummary {
    fn from(event: event::Model) -> Self {
        Self {
            id: event.id,
            title: event.title,
            description: event.description,
            kind: event.kind,
            status: event.status,
            scheduled_start_at: event.scheduled_start_at,
            scheduled_end_at: event.scheduled_end_at,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ZincEventResponse {
    event: ZincEventSummary,
    /// Join link for this server, when configured.
    #[schema(required)]
    join_url: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ZincEventResult {
    player: crate::api::v1::PlayerSummary,
    position: i64,
    data: EventResultData,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    updated_at: OffsetDateTime,
}

#[utoipa::path(
    get, path = "/api/v1/zinc/events", operation_id = "list_zinc_events", tag = "zinc",
    params(ZincEventQuery, PaginationQuery),
    responses(
        (status = 200, description = "Events for the configured Zinc server; active events first, followed by the schedule", body = PaginatedResponse<ZincEventSummary>),
        (status = 400, description = "Invalid filter or pagination", body = ErrorResponse)
    )
)]
pub(crate) async fn list_events(
    Query(query): Query<ZincEventQuery>,
    Query(pagination): Query<PaginationQuery>,
    State(state): State<ApiState>,
) -> Result<Json<PaginatedResponse<ZincEventSummary>>, ApiError> {
    let offset = pagination.offset()?;
    let view = query.view.unwrap_or_default();
    let mut select =
        event::Entity::find().filter(event::Column::ServerId.eq(&state.zinc_server_id));
    let past = [
        EventStatus::AwaitingResults,
        EventStatus::Completed,
        EventStatus::Cancelled,
    ];
    select = match view {
        ZincEventView::Upcoming => select.filter(event::Column::Status.is_in([
            EventStatus::Scheduled,
            EventStatus::Active,
            EventStatus::Paused,
        ])),
        ZincEventView::Past => select.filter(event::Column::Status.is_in(past)),
        ZincEventView::All => select,
    };
    if let Some(kind) = query.kind {
        select = select.filter(event::Column::Kind.eq(kind));
    }
    let transaction = state.read_transaction().await?;
    let total = select.clone().count(&transaction).await?;
    let priority: Expr = Expr::case(event::Column::Status.eq(EventStatus::Active), 0)
        .finally(1)
        .into();
    let items = select
        .order_by_asc(priority)
        .order_by_with_nulls(
            event::Column::ScheduledStartAt,
            if view == ZincEventView::Past {
                Order::Desc
            } else {
                Order::Asc
            },
            NullOrdering::Last,
        )
        .order_by_desc(event::Column::CreatedAt)
        .order_by_asc(event::Column::Id)
        .offset(offset)
        .limit(pagination.per_page)
        .all(&transaction)
        .await?;
    transaction.commit().await?;
    Ok(Json(pagination.response(
        items.into_iter().map(Into::into).collect(),
        total,
    )))
}

#[utoipa::path(
    get, path = "/api/v1/zinc/events/{id}", operation_id = "get_zinc_event", tag = "zinc",
    params(("id" = i64, Path, description = "Event occurrence number")),
    responses(
        (status = 200, description = "Event information and server join link", body = ZincEventResponse),
        (status = 404, description = "Event not found on this server", body = ErrorResponse)
    )
)]
pub(crate) async fn get_event(
    Path(id): Path<i64>,
    State(state): State<ApiState>,
) -> Result<Json<ZincEventResponse>, ApiError> {
    let event = event::Entity::find_by_id(id)
        .filter(event::Column::ServerId.eq(&state.zinc_server_id))
        .one(&state.database)
        .await?
        .ok_or_else(|| ApiError::not_found("zinc_event_not_found", "Event"))?;
    Ok(Json(ZincEventResponse {
        event: event.into(),
        join_url: state.zinc_join_url,
    }))
}

#[utoipa::path(
    get, path = "/api/v1/zinc/events/{id}/results", operation_id = "list_zinc_event_results", tag = "zinc",
    params(("id" = i64, Path, description = "Event occurrence number"), PaginationQuery),
    responses(
        (status = 200, description = "Computed classification, with tied positions allowed. Provisional until the event is completed.", body = PaginatedResponse<ZincEventResult>),
        (status = 400, description = "Invalid pagination", body = ErrorResponse),
        (status = 404, description = "Event not found on this server", body = ErrorResponse)
    )
)]
pub(crate) async fn list_results(
    Path(id): Path<i64>,
    Query(pagination): Query<PaginationQuery>,
    State(state): State<ApiState>,
) -> Result<Json<PaginatedResponse<ZincEventResult>>, ApiError> {
    let offset = pagination.offset()?;
    let tx = state.read_transaction().await?;
    let event = event::Entity::find_by_id(id)
        .filter(event::Column::ServerId.eq(&state.zinc_server_id))
        .one(&tx)
        .await?
        .ok_or_else(|| ApiError::not_found("zinc_event_not_found", "Event"))?;
    let page = event
        .results(&tx, pagination.per_page, offset)
        .await
        .map_err(|error| ApiError::internal(&error, "event results"))?
        .into_page();
    let (rows, total) = (page.items, page.total);
    let players = super::players(&state, rows.iter().map(|row| row.player_id)).await?;
    let items = rows
        .into_iter()
        .map(|row| {
            if row.data.kind() != event.kind {
                return Err(ApiError::internal(&row.event_id, "event result format"));
            }
            Ok(ZincEventResult {
                player: players
                    .get(&row.player_id)
                    .cloned()
                    .ok_or_else(|| ApiError::internal(&row.player_id, "event result player"))?,
                position: row.position,
                data: row.data,
                updated_at: row.updated_at,
            })
        })
        .collect::<Result<Vec<_>, ApiError>>()?;
    tx.commit().await?;
    Ok(Json(pagination.response(items, total)))
}
