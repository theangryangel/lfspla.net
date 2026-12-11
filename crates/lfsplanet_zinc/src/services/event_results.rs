//! One result per driver. Event formats compute rankings when read.

use anyhow::{Context, ensure};
use sea_orm::{
    ActiveModelTrait, DatabaseConnection, EntityTrait, QuerySelect, Set, TransactionTrait,
    sea_query::OnConflict,
};
use time::OffsetDateTime;

use crate::models::{
    event::{self, EventKind, EventStatus},
    event_result::{self, EventResultData},
};

/// Save one player's current best/classified result. Every reader derives the
/// ranking from the event format; no other player's row needs updating.
pub async fn record(
    database: &DatabaseConnection,
    event_id: i64,
    player_id: i64,
    data: EventResultData,
) -> anyhow::Result<()> {
    let tx = database.begin().await?;
    let event = event::Entity::find_by_id(event_id)
        .lock_exclusive()
        .one(&tx)
        .await?
        .context("unknown event")?;
    ensure!(
        matches!(
            event.status,
            EventStatus::Active | EventStatus::Paused | EventStatus::AwaitingResults
        ),
        "results can only change for an open event"
    );
    ensure!(event.kind != EventKind::Idle, "Idle has no results");
    ensure!(
        data.kind() == event.kind,
        "result data does not match the event format"
    );
    data.validate()?;
    event_result::Entity::insert(event_result::ActiveModel {
        event_id: Set(event_id),
        player_id: Set(player_id),
        data: Set(data),
        updated_at: Set(OffsetDateTime::now_utc()),
    })
    .on_conflict(
        OnConflict::columns([
            event_result::Column::EventId,
            event_result::Column::PlayerId,
        ])
        .update_columns([event_result::Column::Data, event_result::Column::UpdatedAt])
        .to_owned(),
    )
    .exec_without_returning(&tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Freeze the current classification after the event has stopped. This does
/// not award points or write a Zinc race. Repeating finalisation is harmless.
pub async fn finalise(database: &DatabaseConnection, event_id: i64) -> anyhow::Result<()> {
    let tx = database.begin().await?;
    let event = event::Entity::find_by_id(event_id)
        .lock_exclusive()
        .one(&tx)
        .await?
        .context("unknown event")?;
    if event.status != EventStatus::Completed {
        ensure!(
            matches!(
                event.status,
                EventStatus::Paused | EventStatus::AwaitingResults
            ),
            "stop the event before finalising results"
        );
        ensure!(event.kind != EventKind::Idle, "Idle has no results");
        let mut event: event::ActiveModel = event.into();
        event.status = Set(EventStatus::Completed);
        event.updated_at = Set(OffsetDateTime::now_utc());
        event.update(&tx).await?;
    }
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod database_tests {
    use super::*;
    use crate::services::events;
    use lfsplanet_core::models::player::Model as Player;
    use sea_orm::SqlxPostgresConnector;

    fn shortcut(time: i64) -> EventResultData {
        EventResultData::Shortcut {
            vehicle: "XFG".into(),
            best_time_ms: time,
            attempts: 3,
        }
    }

    async fn occurrence(db: &DatabaseConnection, kind: EventKind) -> anyhow::Result<event::Model> {
        let mut event: event::ActiveModel = events::create_idle(db, "default").await?.into();
        event.kind = Set(kind);
        event.status = Set(EventStatus::Paused);
        Ok(event.update(db).await?)
    }

    #[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
    #[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
    async fn improvements_update_the_leaderboard_and_final_results_are_frozen(
        pool: sqlx::PgPool,
    ) -> anyhow::Result<()> {
        let db = SqlxPostgresConnector::from_sqlx_postgres_pool(pool);
        let a = Player::record_seen(&db, "event-a", "Alice").await?.id;
        let b = Player::record_seen(&db, "event-b", "Bob").await?.id;
        let c = Player::record_seen(&db, "event-c", "Carol").await?.id;
        let event = occurrence(&db, EventKind::Shortcut).await?;
        record(&db, event.id, a, shortcut(42_000)).await?;
        record(&db, event.id, b, shortcut(43_000)).await?;
        record(&db, event.id, c, shortcut(44_000)).await?;
        record(&db, event.id, b, shortcut(41_000)).await?;
        let page = event.results(&db, 10, 0).await?;
        let page = page.into_page();
        assert_eq!(
            page.items
                .iter()
                .map(|row| (row.player_id, row.position))
                .collect::<Vec<_>>(),
            [(b, 1), (a, 2), (c, 3)]
        );
        record(&db, event.id, a, shortcut(41_000)).await?;
        let page = event.results(&db, 2, 1).await?.into_page();
        assert_eq!(page.total, 3);
        assert_eq!(
            page.items
                .iter()
                .map(|row| row.position)
                .collect::<Vec<_>>(),
            [1, 3]
        );
        finalise(&db, event.id).await?;
        assert!(record(&db, event.id, a, shortcut(39_000)).await.is_err());
        assert_eq!(crate::models::stats::driver_totals(&db, b).await?.points, 0);
        Ok(())
    }

    #[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
    #[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
    async fn precision_ranks_by_distance_from_target_in_both_directions(
        pool: sqlx::PgPool,
    ) -> anyhow::Result<()> {
        let db = SqlxPostgresConnector::from_sqlx_postgres_pool(pool);
        let a = Player::record_seen(&db, "event-a", "Alice").await?.id;
        let b = Player::record_seen(&db, "event-b", "Bob").await?.id;
        let c = Player::record_seen(&db, "event-c", "Carol").await?.id;
        let precision = occurrence(&db, EventKind::Precision).await?;
        for (player, elapsed) in [(a, 90_100), (b, 89_900), (c, 89_500)] {
            record(
                &db,
                precision.id,
                player,
                EventResultData::Precision {
                    target_ms: 90_000,
                    elapsed_ms: elapsed,
                    rounds_completed: 6,
                },
            )
            .await?;
        }
        let page = precision.results(&db, 10, 0).await?.into_page();
        assert_eq!(
            page.items
                .iter()
                .map(|row| row.position)
                .collect::<Vec<_>>(),
            [1, 1, 3]
        );
        Ok(())
    }
}
