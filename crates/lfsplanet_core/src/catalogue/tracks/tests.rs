use super::*;
use crate::catalogue;
use sea_orm::SqlxPostgresConnector;

#[sqlx::test(migrator = "crate::db::MIGRATOR")]
#[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
async fn artwork_attachments_are_stable_and_gc_discovers_all_parent_references(
    pool: sqlx::PgPool,
) -> anyhow::Result<()> {
    let database = SqlxPostgresConnector::from_sqlx_postgres_pool(pool.clone());
    let store = object_store::memory::InMemory::new();
    let directory = tempfile::tempdir()?;
    let file = directory.path().join("BL1.svg");
    let yaml = directory.path().join("BL1.yaml");
    std::fs::write(&file, "<svg/>")?;
    std::fs::write(
        &yaml,
        "kind: Location\nid: BL\nname: Blackwood\ntracks:\n  - id: BL1\n    outline: ./BL1.svg\n",
    )?;
    let documents = catalogue::load::files(std::slice::from_ref(&yaml))?;
    let preview = catalogue::seed(&database, &documents, None, true).await?;
    assert_eq!(preview.tracks, ["BL1"]);
    assert_eq!(crate::test_support::count(&pool, "track").await?, 0);
    let count = crate::test_support::count(&pool, "attachment").await?;
    assert_eq!(count, 0);
    assert_eq!(
        catalogue::seed(&database, &documents, Some(&store), false)
            .await?
            .tracks,
        ["BL1"]
    );
    assert_eq!(crate::test_support::count(&pool, "track").await?, 1);
    sqlx::query("INSERT INTO track (id, name, license, location, reverse, open_configuration, sequence) VALUES ('BL2', 'Preserve BL2 metadata', 'demo', 'BL', false, false, 999)")
        .execute(&pool).await?;
    let original = Entity::find_by_id(crate::track_id::TrackId(Track::Bl1))
        .one(&database)
        .await?
        .unwrap();
    assert!(
        catalogue::seed(&database, &documents, Some(&store), false)
            .await?
            .tracks
            .is_empty()
    );
    assert_eq!(
        Entity::find_by_id(original.id)
            .one(&database)
            .await?
            .unwrap()
            .outline_attachment_id,
        original.outline_attachment_id
    );
    // Omitted fields preserve attachments too.
    std::fs::write(
        &yaml,
        "kind: Location\nid: BL\nname: Blackwood\ntracks:\n  - id: BL1\n",
    )?;
    let omitted = catalogue::load::files(&[yaml])?;
    catalogue::seed(&database, &omitted, Some(&store), false).await?;
    assert_eq!(
        Entity::find_by_id(original.id)
            .one(&database)
            .await?
            .unwrap()
            .outline_attachment_id,
        original.outline_attachment_id
    );
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT name FROM track WHERE id = 'BL2'")
            .fetch_one(&pool)
            .await?,
        "Preserve BL2 metadata"
    );
    let sweep = crate::test_support::sweep(&store, &database).await?;
    assert_eq!(sweep.referenced, 1);
    // A new parent table needs no GC code changes, including quoted identifiers.
    sqlx::raw_sql(
        "CREATE TABLE \"other attachment parent\" (\"file id\" BIGINT REFERENCES attachment(id));",
    )
    .execute(&pool)
    .await?;
    sqlx::query("INSERT INTO \"other attachment parent\" VALUES ($1)")
        .bind(original.outline_attachment_id)
        .execute(&pool)
        .await?;
    sqlx::query("UPDATE track SET outline_attachment_id = NULL WHERE id = 'BL1'")
        .execute(&pool)
        .await?;
    let sweep = crate::test_support::sweep(&store, &database).await?;
    assert_eq!(sweep.referenced, 1);
    sqlx::query("DELETE FROM \"other attachment parent\"")
        .execute(&pool)
        .await?;
    let sweep = crate::test_support::sweep(&store, &database).await?;
    assert_eq!(sweep.eligible, 1);
    Ok(())
}
