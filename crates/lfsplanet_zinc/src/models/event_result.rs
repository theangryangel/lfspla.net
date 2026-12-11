//! One driver's current or final classification in an event.

use anyhow::ensure;
use sea_orm::{DbBackend, FromJsonQueryResult, FromQueryResult, Statement, entity::prelude::*};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::event::EventKind;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "zinc_event_result")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub event_id: i64,
    #[sea_orm(primary_key, auto_increment = false)]
    pub player_id: i64,
    pub data: EventResultData,
    pub updated_at: TimeDateTimeWithTimeZone,
}

impl ActiveModelBehavior for ActiveModel {}

#[derive(Clone, Debug, PartialEq, FromQueryResult)]
pub struct RankedResult {
    pub event_id: i64,
    pub player_id: i64,
    pub position: i64,
    pub data: EventResultData,
    pub updated_at: TimeDateTimeWithTimeZone,
}

#[derive(Debug, Default)]
pub struct ResultPage {
    pub items: Vec<RankedResult>,
    pub total: u64,
}

#[derive(Debug)]
pub enum EventResults {
    Idle,
    Shortcut(ResultPage),
    Precision(ResultPage),
}

impl EventResults {
    pub fn into_page(self) -> ResultPage {
        match self {
            Self::Idle => ResultPage::default(),
            Self::Shortcut(page) | Self::Precision(page) => page,
        }
    }
}

/// Rank before pagination. Only fixed, format-owned SQL expressions are used.
pub(super) async fn ranked(
    event: &super::event::Model,
    database: &impl ConnectionTrait,
    limit: u64,
    offset: u64,
) -> anyhow::Result<ResultPage> {
    use sea_orm::{ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter};
    let ranking = match event.kind {
        EventKind::Shortcut => "RANK() OVER (ORDER BY (data->>'best_time_ms')::BIGINT)",
        EventKind::Precision => {
            "RANK() OVER (ORDER BY ABS((data->>'elapsed_ms')::BIGINT - (data->>'target_ms')::BIGINT))"
        }
        EventKind::Idle => return Ok(ResultPage::default()),
    };
    let total = Entity::find()
        .filter(Column::EventId.eq(event.id))
        .count(database)
        .await?;
    let items = RankedResult::find_by_statement(Statement::from_sql_and_values(
        DbBackend::Postgres,
        format!("WITH classified AS (SELECT event_id, player_id, data, updated_at, {ranking} AS position FROM zinc_event_result WHERE event_id = $1) SELECT * FROM classified ORDER BY position ASC, player_id ASC LIMIT $2 OFFSET $3"),
        [event.id.into(), i64::try_from(limit)?.into(), i64::try_from(offset)?.into()],
    )).all(database).await?;
    Ok(ResultPage { items, total })
}

/// Each format owns its result values and the database ordering used to rank them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, FromJsonQueryResult, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum EventResultData {
    Shortcut {
        vehicle: String,
        best_time_ms: i64,
        attempts: u32,
    },
    Precision {
        target_ms: i64,
        elapsed_ms: i64,
        rounds_completed: u32,
    },
}

impl EventResultData {
    pub fn kind(&self) -> EventKind {
        match self {
            Self::Shortcut { .. } => EventKind::Shortcut,
            Self::Precision { .. } => EventKind::Precision,
        }
    }

    pub fn validate(&self) -> anyhow::Result<()> {
        match self {
            Self::Shortcut {
                vehicle,
                best_time_ms,
                attempts,
            } => {
                ensure!(!vehicle.trim().is_empty(), "a vehicle is required");
                ensure!(
                    *best_time_ms > 0 && *attempts > 0,
                    "a Shortcut result needs a positive time and attempt count"
                );
            }
            Self::Precision {
                target_ms,
                elapsed_ms,
                rounds_completed,
            } => {
                ensure!(
                    *target_ms > 0 && *elapsed_ms > 0 && *rounds_completed > 0,
                    "a precision result needs positive times and a completed round"
                );
            }
        }
        Ok(())
    }
}
