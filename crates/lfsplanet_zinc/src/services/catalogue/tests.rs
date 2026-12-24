use std::path::Path;

use insim::core::vehicle::Vehicle;
use insim_extra::commands::time::{Month, TimeOfDay};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, SqlxPostgresConnector, TransactionTrait};

use super::*;
use crate::models::{
    combo, combo_class, combo_vehicle, track as zinc_track, vehicle as zinc_vehicle,
    vehicle_class_vehicle,
};

const SAMPLE_CLASSES: &str = r"
classes:
  - name: Starter
    description: Entry machinery
    vehicles:
      - vehicle: UF1
      - vehicle: XFG
  - name: TB2
    vehicles:
      - vehicle: LX4
        tyres: [RoadSuper, RoadNormal]
  - name: TBO
    vehicles:
      - vehicle: XRT
  - name: Super Touring
    vehicles:
      - vehicle: LX4
";

const SAMPLE_TRACK: &str = r#"
track: SO1
combos:
  - id: south-city-classic
    length: { laps: 5 }
    start: reverse
    must_pit: true
    min_players: 4
    times:
      - set: { at: "17:00", date: 21 Mar, speed: 60 }
      - live
    classes: [Starter, TBO]
    vehicles:
      - vehicle: LX4
        tyres: [RoadNormal, RoadSuper]
  - id: south-city-subset
    length: { laps: 4 }
    class: Starter
    vehicles: [UF1]
"#;

#[test]
fn validates_classes_tracks_and_embedded_combos() {
    let classes: ZincClassesDefinition = serde_saphyr::from_str(SAMPLE_CLASSES).unwrap();
    let track: ZincTrackDefinition = serde_saphyr::from_str(SAMPLE_TRACK).unwrap();
    assert_eq!(track.resolved_id(Path::new("so1.yaml")).unwrap(), "so1");
    validate(
        &[SourceClasses {
            source: "classes.yaml".into(),
            definition: classes,
        }],
        &[SourceTrack {
            source: "so1.yaml".into(),
            definition: track,
        }],
    )
    .unwrap();
}

#[test]
fn rejects_invalid_definitions() {
    for yaml in [
        "classes: []\n",
        "classes:\n  - name: Starter\n    vehicles:\n      - vehicle: UF1\n      - vehicle: UF1\n",
        "classes:\n  - name: Starter\n    vehicles: []\n",
        "classes:\n  - name: Starter\n    vehicles:\n      - vehicle: UF1\n  - name: starter\n    vehicles:\n      - vehicle: XFG\n",
    ] {
        let def: ZincClassesDefinition = serde_saphyr::from_str(yaml).unwrap();
        assert!(
            validate(
                &[SourceClasses {
                    source: "classes.yaml".into(),
                    definition: def
                }],
                &[],
            )
            .is_err(),
            "accepted {yaml:?}"
        );
    }

    for combo_yaml in [
        "id: Bad_Id\n    length: { laps: 3 }",
        "id: c\n    length: { laps: 105 }",
        "id: c\n    length: { laps: 3 }\n    races: 0",
        "id: c\n    length: { laps: 3 }\n    vehicles: [UF1, UF1]",
        "id: c\n    length: { laps: 3 }\n    classes: [Starter, starter]",
        "id: c\n    length: { laps: 3 }\n    class: Starter\n    classes: [TBO]",
        "id: c\n    length: { laps: 3 }\n    weight: -0.5",
        "id: c\n    length: { laps: 3 }\n    min_players: 0",
    ] {
        let yaml = format!("track: BL1\ncombos:\n  - {combo_yaml}\n");
        let def: ZincTrackDefinition = serde_saphyr::from_str(&yaml).unwrap();
        assert!(
            validate(
                &[],
                &[SourceTrack {
                    source: "bl1.yaml".into(),
                    definition: def
                }],
            )
            .is_err(),
            "accepted {combo_yaml:?}"
        );
    }
}

#[sqlx::test(migrator = "lfsplanet_core::db::MIGRATOR")]
#[cfg_attr(not(feature = "test-database"), ignore = "requires PostgreSQL")]
async fn seeds_idempotently_and_converts_to_director_combo(
    pool: sqlx::PgPool,
) -> anyhow::Result<()> {
    let database = SqlxPostgresConnector::from_sqlx_postgres_pool(pool);
    lfsplanet_core::catalogue::fixtures::tracks(&database).await?;
    lfsplanet_core::catalogue::fixtures::vehicles(&database).await?;

    let classes = vec![SourceClasses {
        source: "classes.yaml".into(),
        definition: serde_saphyr::from_str(SAMPLE_CLASSES)?,
    }];
    let tracks = vec![SourceTrack {
        source: "so1.yaml".into(),
        definition: serde_saphyr::from_str(SAMPLE_TRACK)?,
    }];

    let tx = database.begin().await?;
    let first = apply(&tx, &classes, &tracks).await?;
    tx.commit().await?;
    assert!(first.vehicles_changed);
    assert_eq!(first.tracks, vec!["so1"]);
    assert_eq!(
        first.combos,
        vec!["south-city-classic", "south-city-subset"]
    );

    // Re-applying the same documents is a no-op.
    let tx = database.begin().await?;
    let second = apply(&tx, &classes, &tracks).await?;
    tx.commit().await?;
    assert!(second.is_empty());

    let stored_track = zinc_track::Entity::find_by_id("so1")
        .one(&database)
        .await?
        .expect("track stored");
    let stored_combo = combo::Entity::find_by_id("south-city-classic")
        .one(&database)
        .await?
        .expect("combo stored");
    let class_rows = combo_class::Entity::find()
        .filter(combo_class::Column::ComboId.eq("south-city-classic"))
        .all(&database)
        .await?;
    assert_eq!(class_rows.len(), 2);

    // Inline LX3 shares the exact same zinc_vehicle spec row as TB2's LX3
    // even though tyres were listed in a different order.
    let vehicle_rows = combo_vehicle::Entity::find()
        .filter(combo_vehicle::Column::ComboId.eq("south-city-classic"))
        .all(&database)
        .await?;
    assert_eq!(vehicle_rows.len(), 1);
    let stored_lx3 = zinc_vehicle::Entity::find_by_id(vehicle_rows[0].zinc_vehicle_id)
        .one(&database)
        .await?
        .expect("lx3 stored");
    assert_eq!(stored_lx3.tyres.names(), ["RoadNormal", "RoadSuper"]);
    assert!(stored_lx3.active);
    let tb2_members = vehicle_class_vehicle::Entity::find()
        .filter(vehicle_class_vehicle::Column::ClassName.eq("TB2"))
        .all(&database)
        .await?;
    assert_eq!(tb2_members.len(), 1);
    assert_eq!(tb2_members[0].zinc_vehicle_id, stored_lx3.id);

    // Class subset combo stores class_name = Some("Starter") on zinc_combo_vehicle.
    let subset_rows = combo_vehicle::Entity::find()
        .filter(combo_vehicle::Column::ComboId.eq("south-city-subset"))
        .all(&database)
        .await?;
    assert_eq!(subset_rows.len(), 1);
    assert_eq!(subset_rows[0].class_name.as_deref(), Some("Starter"));
    assert_eq!(stored_combo.min_players, Some(4));

    let director_config = stored_combo.to_director_config(
        &stored_track,
        [Vehicle::Uf1, Vehicle::Xfg, Vehicle::Xrt, Vehicle::Lx4],
    )?;
    assert!(matches!(
        director_config.time,
        Some(
            TimeOfDay::Set {
                date: Some((21, Month::Mar)),
                at: Some((17, 0)),
                utc: None,
                speed: 60,
            } | TimeOfDay::Live { .. }
        )
    ));
    Ok(())
}
