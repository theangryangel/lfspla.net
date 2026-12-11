//! One scheduled event occurrence. Its lifecycle does not depend on races.

use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "zinc_event")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    /// Internal identity for repeatable demo insertion; absent on real events.
    pub demo_key: Option<String>,
    pub server_id: String,
    pub title: String,
    pub description: String,
    pub kind: EventKind,
    pub status: EventStatus,
    /// Format-owned configuration; only Idle is executable initially.
    pub config: Json,
    /// Advertised times, not automatic start/stop triggers.
    pub scheduled_start_at: TimeDateTimeWithTimeZone,
    pub scheduled_end_at: Option<TimeDateTimeWithTimeZone>,
    pub created_at: TimeDateTimeWithTimeZone,
    pub updated_at: TimeDateTimeWithTimeZone,
}

impl ActiveModelBehavior for ActiveModel {}

impl Model {
    /// Typed classification for this event's format, ranked by the database.
    /// Use a read transaction for a consistent page and total.
    pub async fn results(
        &self,
        database: &impl sea_orm::ConnectionTrait,
        limit: u64,
        offset: u64,
    ) -> anyhow::Result<super::event_result::EventResults> {
        use super::event_result::{self, EventResults};
        let page = event_result::ranked(self, database, limit, offset).await?;
        Ok(match self.kind {
            EventKind::Idle => EventResults::Idle,
            EventKind::Shortcut => EventResults::Shortcut(page),
            EventKind::Precision => EventResults::Precision(page),
        })
    }
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize, ToSchema,
)]
#[serde(rename_all = "snake_case")]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub enum EventKind {
    #[sea_orm(string_value = "idle")]
    Idle,
    #[sea_orm(string_value = "shortcut")]
    Shortcut,
    #[sea_orm(string_value = "precision")]
    Precision,
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize, ToSchema,
)]
#[serde(rename_all = "snake_case")]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub enum EventStatus {
    #[sea_orm(string_value = "scheduled")]
    Scheduled,
    #[sea_orm(string_value = "active")]
    Active,
    #[sea_orm(string_value = "paused")]
    Paused,
    #[sea_orm(string_value = "awaiting_results")]
    AwaitingResults,
    #[sea_orm(string_value = "completed")]
    Completed,
    #[sea_orm(string_value = "cancelled")]
    Cancelled,
}
