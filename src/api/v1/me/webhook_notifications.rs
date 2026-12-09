//! Delivery status for the current player's webhook notifications.

use crate::api::{
    ApiError, ApiState, ErrorResponse, PaginatedResponse, PaginationQuery,
    extractors::BrowserAuthenticatedPlayer,
};
use axum::{
    Json,
    extract::{Query, State},
};
use lfsplanet_hotlaps::models::{webhook, webhook_notification as notification};
use sea_orm::{
    ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder, QuerySelect, RelationTrait,
    sea_query::JoinType,
};
use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum DeliveryStatus {
    Pending,
    Delivered,
    Failed,
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct WebhookNotificationResponse {
    id: i64,
    webhook_name: String,
    event_kind: webhook::WebhookEventKind,
    status: DeliveryStatus,
    attempt_count: i32,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime, required)]
    next_attempt_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime, required)]
    delivered_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime, required)]
    failed_at: Option<OffsetDateTime>,
    error_detail: Option<String>,
}

#[utoipa::path(
    get,
    path = "/api/v1/me/webhooks/notifications",
    operation_id = "list_webhook_notifications",
    tag = "webhooks",
    security(("cookie_session" = [])),
    params(PaginationQuery),
    responses(
        (status = 200, description = "Current player's webhook delivery status", body = PaginatedResponse<WebhookNotificationResponse>),
        (status = 400, description = "Invalid pagination", body = ErrorResponse),
        (status = 401, description = "Browser authentication required", body = ErrorResponse)
    )
)]
pub(crate) async fn list(
    Query(pagination): Query<PaginationQuery>,
    State(state): State<ApiState>,
    BrowserAuthenticatedPlayer(player): BrowserAuthenticatedPlayer,
) -> Result<Json<PaginatedResponse<WebhookNotificationResponse>>, ApiError> {
    let offset = pagination.offset()?;
    let transaction = state.read_transaction().await?;
    let notifications = notification::Entity::find()
        .join(JoinType::InnerJoin, notification::Relation::Webhook.def())
        .filter(webhook::Column::PlayerId.eq(player.id))
        .order_by_desc(notification::Column::CreatedAt)
        .order_by_desc(notification::Column::Id);
    let total = notifications.clone().count(&transaction).await?;
    let rows = notifications
        .find_also_related(webhook::Entity)
        .offset(offset)
        .limit(pagination.per_page)
        .all(&transaction)
        .await?;
    let items = rows
        .into_iter()
        .map(|(notification, webhook)| {
            let webhook_name = webhook.map(|w| w.name).ok_or_else(|| {
                ApiError::internal(&notification.webhook_id, "webhook notification destination")
            })?;
            let status = if notification.delivered_at.is_some() {
                DeliveryStatus::Delivered
            } else if notification.failed_at.is_some() {
                DeliveryStatus::Failed
            } else {
                DeliveryStatus::Pending
            };
            Ok(WebhookNotificationResponse {
                id: notification.id,
                webhook_name,
                event_kind: notification.event_kind,
                status,
                attempt_count: notification.attempt_count,
                created_at: notification.created_at,
                next_attempt_at: matches!(status, DeliveryStatus::Pending)
                    .then_some(notification.next_attempt_at),
                delivered_at: notification.delivered_at,
                failed_at: notification.failed_at,
                error_detail: notification.error_detail,
            })
        })
        .collect::<Result<Vec<_>, ApiError>>()?;
    transaction.commit().await?;
    Ok(Json(pagination.response(items, total)))
}
