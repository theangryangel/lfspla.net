//! Dependencies shared by API request handlers.

use std::sync::Arc;

use object_store::ObjectStore;
use sea_orm::{
    AccessMode, DatabaseConnection, DatabaseTransaction, IsolationLevel, TransactionTrait,
};

use super::ApiError;
use crate::settings::HotlapSettings;
use lfsplanet_lfs_net_api::OAuthProvider;

/// Shared API dependencies.
#[derive(Clone)]
pub struct ApiState {
    pub(crate) database: DatabaseConnection,
    pub(crate) oauth: Option<OAuthProvider>,
    pub(crate) object_store: Arc<dyn ObjectStore>,
    pub(crate) hotlaps: HotlapSettings,
    pub(crate) site_notice: Option<String>,
    pub(crate) zinc_join_url: Option<String>,
}

impl axum::extract::FromRef<ApiState> for DatabaseConnection {
    fn from_ref(state: &ApiState) -> Self {
        state.database.clone()
    }
}

impl ApiState {
    /// Starts a read-only `REPEATABLE READ` transaction so paginated queries and
    /// their totals observe the same snapshot.
    pub(crate) async fn read_transaction(&self) -> Result<DatabaseTransaction, ApiError> {
        Ok(self
            .database
            .begin_with_config(
                Some(IsolationLevel::RepeatableRead),
                Some(AccessMode::ReadOnly),
            )
            .await?)
    }
}

#[cfg(test)]
impl ApiState {
    /// Test state with an in-memory object store and default settings.
    pub(crate) fn for_tests(database: DatabaseConnection) -> Self {
        Self {
            database,
            oauth: None,
            object_store: Arc::new(object_store::memory::InMemory::new()),
            hotlaps: HotlapSettings::default(),
            site_notice: None,
            zinc_join_url: None,
        }
    }
}
