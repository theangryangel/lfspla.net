use super::*;
use sea_orm::SqlxPostgresConnector;

fn processor(pool: sqlx::PgPool) -> HotlapValidation {
    HotlapValidation {
        database: SqlxPostgresConnector::from_sqlx_postgres_pool(pool),
        object_store: Arc::new(object_store::memory::InMemory::new()),
        runtime: lfsplanet_lfs_installations::RuntimeConfig::default(),
        installation_root: "/srv/lfs".into(),
        settings: ValidationSettings::default(),
    }
}

#[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
#[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
async fn failed_validation_errors_and_leaves_hotlap_pending(
    pool: sqlx::PgPool,
) -> anyhow::Result<()> {
    sqlx::raw_sql(crate::test_support::FIXTURE_SQL)
        .execute(&pool)
        .await?;
    let hotlap_id: i64 = sqlx::query_scalar("SELECT id FROM hotlap")
        .fetch_one(&pool)
        .await?;
    assert!(
        processor(pool.clone())
            .process(ValidateHotlap { hotlap_id })
            .await
            .is_err()
    );
    let (state, code, error): (String, Option<i16>, Option<String>) =
        sqlx::query_as("SELECT state, hlvc_result_code, error_detail FROM hotlap WHERE id = $1")
            .bind(hotlap_id)
            .fetch_one(&pool)
            .await?;
    assert_eq!((state.as_str(), code, error), ("pending", None, None));
    Ok(())
}

#[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
#[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
async fn missing_or_already_validated_hotlap_completes_cleanly(
    pool: sqlx::PgPool,
) -> anyhow::Result<()> {
    sqlx::raw_sql(crate::test_support::FIXTURE_SQL)
        .execute(&pool)
        .await?;
    let hotlap_id: i64 = sqlx::query_scalar("SELECT id FROM hotlap")
        .fetch_one(&pool)
        .await?;
    let processor = processor(pool.clone());

    assert_eq!(
        processor
            .process(ValidateHotlap {
                hotlap_id: hotlap_id + 999
            })
            .await?,
        Outcome::Done
    );

    sqlx::query(
        "UPDATE hotlap SET state = 'valid', hlvc_result_code = 1, finished_at = now() WHERE id = $1",
    )
    .bind(hotlap_id)
    .execute(&pool)
    .await?;
    assert_eq!(
        processor.process(ValidateHotlap { hotlap_id }).await?,
        Outcome::Done
    );
    Ok(())
}
