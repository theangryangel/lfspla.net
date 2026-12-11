//! Repeatable event-page examples. Demo generation never activates a service.

use lfsplanet_zinc::models::{
    event::{self, EventKind, EventStatus},
    event_result::{self, EventResultData},
};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, DatabaseConnection, DbBackend, EntityTrait,
    QueryFilter, Set, Statement, TransactionTrait, sea_query::OnConflict,
};
use time::{Duration, OffsetDateTime};

/// Insert missing examples without changing an existing event's dates or state.
pub(super) async fn populate(
    database: &DatabaseConnection,
    server_id: &str,
    now: OffsetDateTime,
) -> anyhow::Result<u64> {
    let rows = examples().into_iter().map(|example| {
        let start = now + Duration::days(example.days);
        event::ActiveModel {
            demo_key: Set(Some(example.key.into())),
            server_id: Set(server_id.to_owned()),
            title: Set(example.title.into()),
            description: Set(example.description.into()),
            kind: Set(example.kind),
            status: Set(example.status),
            config: Set(serde_json::json!({})),
            scheduled_start_at: Set(start),
            scheduled_end_at: Set(Some(start + Duration::minutes(example.minutes))),
            created_at: Set(now),
            updated_at: Set(now),
            ..Default::default()
        }
    });
    Ok(event::Entity::insert_many(rows)
        .on_conflict(
            OnConflict::columns([event::Column::ServerId, event::Column::DemoKey])
                .do_nothing()
                .to_owned(),
        )
        .exec_without_returning(database)
        .await?)
}

struct Example {
    key: &'static str,
    title: &'static str,
    description: &'static str,
    kind: EventKind,
    status: EventStatus,
    days: i64,
    minutes: i64,
}

/// Results use existing demo drivers and do not create players or award points.
pub(super) async fn populate_results(
    database: &DatabaseConnection,
    server_id: &str,
    now: OffsetDateTime,
) -> anyhow::Result<u64> {
    let tx = database.begin().await?;
    let players = tx.query_all_raw(Statement::from_string(DbBackend::Postgres,
        "SELECT id FROM player WHERE EXISTS (SELECT 1 FROM hotlap WHERE hotlap.player_id = player.id AND hotlap.source = 'demo') ORDER BY id LIMIT 6".to_owned())).await?;
    let player_ids = players
        .iter()
        .map(|row| row.try_get::<i64>("", "id"))
        .collect::<Result<Vec<_>, _>>()?;
    if player_ids.is_empty() {
        tx.commit().await?;
        return Ok(0);
    }
    let events = event::Entity::find()
        .filter(event::Column::ServerId.eq(server_id))
        .filter(event::Column::DemoKey.is_in(["completed", "awaiting-results", "paused"]))
        .filter(event::Column::Status.is_in([
            EventStatus::Paused,
            EventStatus::AwaitingResults,
            EventStatus::Completed,
        ]))
        .all(&tx)
        .await?;
    let mut count = 0;
    for event in events {
        let mut rows = Vec::new();
        for (index, player_id) in player_ids.iter().enumerate() {
            let offset = i64::try_from(index)?;
            let data = match event.kind {
                EventKind::Shortcut => EventResultData::Shortcut {
                    vehicle: "XFG".into(),
                    best_time_ms: 42_350 + offset * 731,
                    attempts: 7 + u32::try_from(index)?,
                },
                EventKind::Precision => EventResultData::Precision {
                    target_ms: 90_000,
                    elapsed_ms: 90_000
                        + if index % 2 == 0 {
                            35 + offset * 80
                        } else {
                            -(35 + offset * 80)
                        },
                    rounds_completed: 6,
                },
                EventKind::Idle => continue,
            };
            data.validate()?;
            rows.push(event_result::ActiveModel {
                event_id: Set(event.id),
                player_id: Set(*player_id),
                data: Set(data),
                updated_at: Set(now),
            });
        }
        if !rows.is_empty() {
            count += event_result::Entity::insert_many(rows)
                .on_conflict(
                    OnConflict::columns([
                        event_result::Column::EventId,
                        event_result::Column::PlayerId,
                    ])
                    .do_nothing()
                    .to_owned(),
                )
                .exec_without_returning(&tx)
                .await?;
            // Refresh only the exact old built-in archive copy; preserve edits.
            if event.description
                == "A completed demo event.\n\nDrivers spent 45 minutes finding their fastest path through a Fern Bay layout. This example populates the event archive; it does not include recorded attempts or standings."
            {
                let mut model: event::ActiveModel = event.into();
                model.description = Set("A completed demo event.\n\nDrivers spent 45 minutes finding their fastest path through a Fern Bay layout. Example final standings are shown below; they do not award Zinc points.".into());
                model.update(&tx).await?;
            }
        }
    }
    tx.commit().await?;
    Ok(count)
}

fn examples() -> [Example; 7] {
    [
        Example {
            key: "shortcut",
            title: "Shortcut scramble: Blackwood",
            description: "A demo event. Find the quickest route through a Blackwood autocross layout in the XFG.\n\nUnlimited attempts during the 45-minute session. Your fastest valid run counts. Cross the start and finish gates; pitting abandons your current attempt.\n\nJoin whenever you like during the session. The route and full entry details will be confirmed before the event.",
            kind: EventKind::Shortcut,
            status: EventStatus::Scheduled,
            days: 1,
            minutes: 45,
        },
        Example {
            key: "precision",
            title: "Exactly 90: precision evening",
            description: "A demo event. Everyone starts together. Aim to reach the finish in exactly 90 seconds.\n\nSix short rounds on a marked course. The smallest absolute difference from the target time wins each round. Join between rounds.\n\nComplete every checkpoint and keep moving near the finish. Route and scoring details will be confirmed before the session.",
            kind: EventKind::Precision,
            status: EventStatus::Scheduled,
            days: 7,
            minutes: 30,
        },
        Example {
            key: "paddock",
            title: "Paddock intermission",
            description: "A demo intermission. Take a breather in the lobby between sessions.\n\nWhen activated by an administrator, this event pauses normal Zinc racing and displays a quiet lobby notice. No event results or bonus points are awarded.",
            kind: EventKind::Idle,
            status: EventStatus::Scheduled,
            days: 2,
            minutes: 30,
        },
        Example {
            key: "paused",
            title: "Metronome: session paused",
            description: "A demo event showing a paused session.\n\nThe precision challenge has been paused while the route is checked. A revised start time will appear here when the session is ready to resume.",
            kind: EventKind::Precision,
            status: EventStatus::Paused,
            days: -1,
            minutes: 30,
        },
        Example {
            key: "awaiting-results",
            title: "South City precision challenge",
            description: "A demo event showing results awaiting confirmation.\n\nThe South City precision challenge has finished. Final results are under review. These example results do not award Zinc points.",
            kind: EventKind::Precision,
            status: EventStatus::AwaitingResults,
            days: -2,
            minutes: 60,
        },
        Example {
            key: "completed",
            title: "Shortcut scramble: Fern Bay",
            description: "A completed demo event.\n\nDrivers spent 45 minutes finding their fastest path through a Fern Bay layout. Example final standings are shown below; they do not award Zinc points.",
            kind: EventKind::Shortcut,
            status: EventStatus::Completed,
            days: -7,
            minutes: 45,
        },
        Example {
            key: "cancelled",
            title: "Kyoto shortcut: cancelled",
            description: "A cancelled demo event.\n\nThe planned Kyoto Shortcut session will not run. A replacement date has not been announced.",
            kind: EventKind::Shortcut,
            status: EventStatus::Cancelled,
            days: 5,
            minutes: 120,
        },
    ]
}

#[cfg(test)]
mod database_tests {
    use super::*;
    use lfsplanet_zinc::services::events;
    use sea_orm::{ActiveModelTrait, ColumnTrait, QueryFilter, SqlxPostgresConnector};

    #[sqlx::test(migrations = false)]
    #[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
    async fn numeric_id_migration_preserves_selection_and_demo_identity(
        pool: sqlx::PgPool,
    ) -> anyhow::Result<()> {
        sqlx::raw_sql(include_str!(
            "../../../migrations/20261211120000_zinc_event.sql"
        ))
        .execute(&pool)
        .await?;
        sqlx::query("INSERT INTO zinc_event (id, server_id, title, kind, status) VALUES ('selected', 'default', 'Selected event', 'idle', 'active'), ('demo-0123456789abcdef-shortcut', 'default', 'Old demo', 'shortcut', 'scheduled')").execute(&pool).await?;
        sqlx::raw_sql(include_str!(
            "../../../migrations/20261211130000_zinc_event_numeric_id.sql"
        ))
        .execute(&pool)
        .await?;
        sqlx::raw_sql(include_str!(
            "../../../migrations/20261211140000_zinc_event_required_start.sql"
        ))
        .execute(&pool)
        .await?;
        let database = SqlxPostgresConnector::from_sqlx_postgres_pool(pool);
        let selected = events::active(&database, "default").await?.unwrap();
        assert_eq!(selected.title, "Selected event");
        assert!(selected.demo_key.is_none());
        assert_eq!(selected.scheduled_start_at, selected.created_at);
        assert_eq!(
            populate(&database, "default", OffsetDateTime::now_utc()).await?,
            6
        );
        assert_eq!(
            events::active(&database, "default").await?.unwrap().id,
            selected.id
        );
        Ok(())
    }

    #[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
    #[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
    async fn demo_events_repeat_without_overwriting_edits_or_switching_modes(
        pool: sqlx::PgPool,
    ) -> anyhow::Result<()> {
        let database = SqlxPostgresConnector::from_sqlx_postgres_pool(pool);
        let now = OffsetDateTime::now_utc();
        let current_id = events::create_idle(&database, "default").await?.id;
        events::start(&database, "default", current_id).await?;
        assert!(populate(&database, "default", now).await? > 0);
        let selected = event::Entity::find()
            .filter(event::Column::Kind.eq(EventKind::Shortcut))
            .one(&database)
            .await?
            .unwrap();
        let id = selected.id;
        let start = selected.scheduled_start_at;
        let mut edited: event::ActiveModel = selected.into();
        edited.title = Set("My edited event".into());
        edited.status = Set(EventStatus::Paused);
        edited.update(&database).await?;
        assert_eq!(
            populate(&database, "default", now + Duration::days(1)).await?,
            0
        );
        let preserved = event::Entity::find_by_id(id).one(&database).await?.unwrap();
        assert_eq!(preserved.title, "My edited event");
        assert_eq!(preserved.status, EventStatus::Paused);
        assert_eq!(preserved.scheduled_start_at, start);
        assert_eq!(
            events::active(&database, "default").await?.unwrap().id,
            current_id
        );
        Ok(())
    }
}
