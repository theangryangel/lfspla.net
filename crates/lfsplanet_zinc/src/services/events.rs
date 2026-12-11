//! Persistent event selection. Scheduled times never activate events by themselves.

use anyhow::{Context, ensure};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, DatabaseConnection, DatabaseTransaction,
    DbBackend, EntityTrait, QueryFilter, QuerySelect, Set, Statement, TransactionTrait,
};
use time::OffsetDateTime;

use crate::models::event::{self, EventKind, EventStatus};

pub async fn active(
    database: &impl ConnectionTrait,
    server_id: &str,
) -> anyhow::Result<Option<event::Model>> {
    Ok(event::Entity::find()
        .filter(event::Column::ServerId.eq(server_id))
        .filter(event::Column::Status.eq(EventStatus::Active))
        .one(database)
        .await?)
}

/// Serialize lifecycle writes for one server, including concurrent admin commands.
async fn lock_server(
    database: &DatabaseConnection,
    server_id: &str,
) -> anyhow::Result<DatabaseTransaction> {
    let tx = database.begin().await?;
    tx.execute_raw(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "SELECT pg_advisory_xact_lock(1970302563, hashtext($1))",
        [server_id.into()],
    ))
    .await?;
    Ok(tx)
}

/// Reject formats that do not have an executable service yet, before changing selection.
pub(crate) fn validate(event: &event::Model) -> anyhow::Result<()> {
    ensure!(
        event.kind == EventKind::Idle,
        "this event format is not implemented yet"
    );
    ensure!(
        event
            .config
            .as_object()
            .is_some_and(serde_json::Map::is_empty),
        "idle events require an empty config object"
    );
    Ok(())
}

/// Create a diagnostic Idle occurrence with a generated numeric ID.
pub async fn create_idle(
    database: &DatabaseConnection,
    server_id: &str,
) -> anyhow::Result<event::Model> {
    let now = OffsetDateTime::now_utc();
    Ok(event::ActiveModel {
        server_id: Set(server_id.to_owned()),
        title: Set("ZINC is taking a breather".into()),
        description: Set("A quiet lobby while normal Zinc is paused.".into()),
        kind: Set(EventKind::Idle),
        status: Set(EventStatus::Scheduled),
        config: Set(serde_json::json!({})),
        scheduled_start_at: Set(now),
        scheduled_end_at: Set(None),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    }
    .insert(database)
    .await?)
}

/// Persist activation. Another active event must be explicitly stopped first.
pub async fn start(database: &DatabaseConnection, server_id: &str, id: i64) -> anyhow::Result<()> {
    let tx = lock_server(database, server_id).await?;
    let event = event::Entity::find_by_id(id)
        .lock_exclusive()
        .one(&tx)
        .await?
        .context("unknown event")?;
    ensure!(
        event.server_id == server_id,
        "event belongs to another server"
    );
    validate(&event)?;
    ensure!(
        matches!(
            event.status,
            EventStatus::Scheduled | EventStatus::Paused | EventStatus::Active
        ),
        "this event is closed and cannot be started"
    );
    if let Some(current) = active(&tx, server_id).await? {
        ensure!(current.id == id, "stop active event '{}' first", current.id);
    }
    let mut event: event::ActiveModel = event.into();
    event.status = Set(EventStatus::Active);
    event.updated_at = Set(OffsetDateTime::now_utc());
    event.update(&tx).await?;
    tx.commit().await?;
    Ok(())
}

/// Pause the live event. This neither finalises results nor awards points.
pub async fn stop(database: &DatabaseConnection, server_id: &str) -> anyhow::Result<()> {
    let tx = lock_server(database, server_id).await?;
    if let Some(event) = active(&tx, server_id).await? {
        let mut event: event::ActiveModel = event.into();
        event.status = Set(EventStatus::Paused);
        event.updated_at = Set(OffsetDateTime::now_utc());
        event.update(&tx).await?;
    }
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod database_tests {
    use super::*;
    use sea_orm::SqlxPostgresConnector;

    #[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
    #[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
    async fn manual_selection_survives_reload_and_is_scoped_to_server(
        pool: sqlx::PgPool,
    ) -> anyhow::Result<()> {
        let db = SqlxPostgresConnector::from_sqlx_postgres_pool(pool);
        let first_event = create_idle(&db, "one").await?;
        let second_event = create_idle(&db, "one").await?;
        let other = create_idle(&db, "two").await?;
        assert!(active(&db, "one").await?.is_none());
        let (first, second) = tokio::join!(
            start(&db, "one", first_event.id),
            start(&db, "one", second_event.id)
        );
        assert_ne!(first.is_ok(), second.is_ok());
        let selected = active(&db, "one").await?.unwrap();
        start(&db, "one", selected.id).await?;
        start(&db, "two", other.id).await?;
        assert!(start(&db, "two", selected.id).await.is_err());
        stop(&db, "one").await?;
        assert!(active(&db, "one").await?.is_none());
        assert_eq!(
            event::Entity::find_by_id(selected.id)
                .one(&db)
                .await?
                .unwrap()
                .status,
            EventStatus::Paused
        );
        assert_eq!(active(&db, "two").await?.unwrap().id, other.id);
        start(&db, "one", selected.id).await?;
        stop(&db, "one").await?;
        let closed_id = selected.id;
        let mut closed: event::ActiveModel = selected.into();
        closed.status = Set(EventStatus::Completed);
        closed.update(&db).await?;
        assert!(start(&db, "one", closed_id).await.is_err());
        let mut unsupported: event::ActiveModel = second_event.into();
        unsupported.kind = Set(EventKind::Shortcut);
        unsupported.status = Set(EventStatus::Scheduled);
        let unsupported = unsupported.update(&db).await?;
        assert!(start(&db, "one", unsupported.id).await.is_err());
        Ok(())
    }
}
