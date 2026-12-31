//! Shared file identities for API responses.

use crate::web::ApiError;
use lfsplanet_core::models::attachment;
use sea_orm::{ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter, prelude::Uuid};
use serde::Serialize;
use std::collections::HashMap;
use utoipa::ToSchema;

/// A stored file. Anyone with its UUID can download it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Attachment {
    /// Opaque public UUID, independent of the storage key.
    #[schema(value_type = String, format = "uuid")]
    pub id: Uuid,
    /// Download address; may be relative to the API origin.
    pub url: String,
    #[schema(required)]
    pub original_filename: Option<String>,
}

impl Attachment {
    pub fn new(id: Uuid, original_filename: Option<String>) -> Self {
        Self {
            id,
            original_filename,
            url: format!("/api/v1/attachments/{id}"),
        }
    }
}

/// Loads file identities in one query for a response collection.
pub fn load(
    database: &impl ConnectionTrait,
    ids: impl IntoIterator<Item = i64>,
) -> impl std::future::Future<Output = Result<HashMap<i64, Attachment>, ApiError>> + Send + '_ {
    let ids: Vec<_> = ids.into_iter().collect();
    async move {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        Ok(attachment::Entity::find()
            .filter(attachment::Column::Id.is_in(ids))
            .all(database)
            .await?
            .into_iter()
            .map(|row| {
                (
                    row.id,
                    Attachment::new(row.public_id, row.original_filename),
                )
            })
            .collect())
    }
}
