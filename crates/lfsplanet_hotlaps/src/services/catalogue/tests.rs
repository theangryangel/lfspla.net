//! Shared catalogue kinds applied against existing hotlap data.

use insim_core::track::Track;
use lfsplanet_core::{
    catalogue::{self, locations::delete},
    models::track::{Entity, location::Entity as LocationEntity},
};
use sea_orm::{EntityTrait, SqlxPostgresConnector};

#[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
#[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
async fn moving_a_nested_track_updates_its_location_and_preserves_references(
    pool: sqlx::PgPool,
) -> anyhow::Result<()> {
    sqlx::raw_sql(crate::test_support::FIXTURE_SQL)
        .execute(&pool)
        .await?;
    let database = SqlxPostgresConnector::from_sqlx_postgres_pool(pool.clone());
    let directory = tempfile::tempdir()?;
    let original_yaml = directory.path().join("BL.yaml");
    let destination_yaml = directory.path().join("custom.yaml");
    let store = object_store::memory::InMemory::new();
    std::fs::write(directory.path().join("BL1.svg"), "<svg/>")?;
    std::fs::write(
        &original_yaml,
        "kind: Location\nid: BL\nname: Blackwood\ntracks:\n  - id: BL1\n    outline: ./BL1.svg\n",
    )?;
    let documents = catalogue::load::files(std::slice::from_ref(&original_yaml))?;
    catalogue::seed(&database, &documents, Some(&store), false).await?;
    let original = Entity::find_by_id(lfsplanet_core::track_id::TrackId(Track::Bl1))
        .one(&database)
        .await?
        .unwrap();
    assert!(original.outline_attachment_id.is_some());

    std::fs::write(&original_yaml, "kind: Location\nid: BL\nname: Blackwood\n")?;
    std::fs::write(
        &destination_yaml,
        "kind: Location\nid: CUSTOM\nname: Custom grouping\ntracks:\n  - id: BL1\n",
    )?;
    let documents = catalogue::load::files(&[original_yaml, destination_yaml])?;
    let preview = catalogue::seed(&database, &documents, None, true).await?;
    assert_eq!(preview.tracks, ["BL1"]);
    assert_eq!(
        Entity::find_by_id(original.id)
            .one(&database)
            .await?
            .unwrap(),
        original
    );
    let applied = catalogue::seed(&database, &documents, None, false).await?;
    assert_eq!(applied.tracks, ["BL1"]);
    let mut expected = original;
    expected.location = "CUSTOM".into();
    assert_eq!(
        Entity::find_by_id(expected.id)
            .one(&database)
            .await?
            .unwrap(),
        expected
    );
    // Moving a track keeps existing chart and hotlap identities intact.
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM hotlap JOIN chart ON chart.id = hotlap.chart_id \
             WHERE chart.track_id = 'BL1' AND hotlap.track = 'BL1'"
        )
        .fetch_one(&pool)
        .await?,
        1
    );
    assert!(
        catalogue::seed(&database, &documents, None, false)
            .await?
            .tracks
            .is_empty()
    );
    Ok(())
}

#[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
#[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
async fn deletion_requires_an_empty_existing_location(pool: sqlx::PgPool) -> anyhow::Result<()> {
    sqlx::raw_sql(crate::test_support::FIXTURE_SQL)
        .execute(&pool)
        .await?;
    let database = SqlxPostgresConnector::from_sqlx_postgres_pool(pool.clone());
    let error = delete(&database, "BL").await.unwrap_err();
    assert!(error.to_string().contains("still contains 1 track(s)"));
    assert!(
        LocationEntity::find_by_id("BL")
            .one(&database)
            .await?
            .is_some()
    );
    let error = delete(&database, "MISSING").await.unwrap_err();
    assert!(error.to_string().contains("was not found"));

    // An empty location's image is left for storage GC, not deleted inline.
    let attachment_id: i64 = sqlx::query_scalar(
        "INSERT INTO attachment (object_key, media_type, extension) \
         VALUES ('location.svg', 'image/svg+xml', 'svg') RETURNING id",
    )
    .fetch_one(&pool)
    .await?;
    sqlx::query("UPDATE track_location SET image_attachment_id = $1 WHERE id = 'OTHER'")
        .bind(attachment_id)
        .execute(&pool)
        .await?;
    delete(&database, "OTHER").await?;
    assert!(
        LocationEntity::find_by_id("OTHER")
            .one(&database)
            .await?
            .is_none()
    );
    assert!(
        lfsplanet_core::models::attachment::Entity::find_by_id(attachment_id)
            .one(&database)
            .await?
            .is_some()
    );
    assert_eq!(crate::test_support::count(&pool, "hotlap").await?, 1);
    Ok(())
}
