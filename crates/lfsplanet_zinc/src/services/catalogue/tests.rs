use std::path::Path;

use insim::core::vehicle::Vehicle;
use insim_extra::commands::time::{Month, TimeOfDay};
use insim_extra::kitcar::director::Handicap;
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, SqlxPostgresConnector, TransactionTrait};

use super::*;
use crate::models::{combo, combo_vehicle, track as zinc_track, vehicle as zinc_vehicle};
use crate::services::server::zinc::licence::{Driver, Ladder};

const SAMPLE_VEHICLES: &str = r"
classes:
  - name: Starter
    description: Entry machinery
    vehicles:
      - vehicle: UF1
        points_required: 0
      - vehicle: XFG
        points_required: 0
  - name: TB2
    vehicles:
      - id: lx3
        vehicle: LX4
        name: LX3
        points_required: 2
        min_safety_rating: 3.0
        tyres: [RoadNormal, RoadSuper]
  - name: TBO
    vehicles:
      - vehicle: XRT
        points_required: 4
  - name: Super Touring
    vehicles:
      - vehicle: LX4
        points_required: 5
";

const SAMPLE_TRACK: &str = r#"
track: SO1
times:
  - set: { at: "17:00", date: 21 Mar, speed: 60 }
  - live
"#;

const SAMPLE_COMBO_CLASSES: &str = r"
track: so1
length: { laps: 5 }
start: reverse
must_pit: true
min_safety_rating: 2.75
min_players: 4
classes: [Starter, TBO]
vehicles: [lx3]
";

#[test]
fn validates_vehicles_tracks_and_combos_with_derived_ids() {
    let vehicles: ZincVehiclesDefinition = serde_saphyr::from_str(SAMPLE_VEHICLES).unwrap();
    let track: ZincTrackDefinition = serde_saphyr::from_str(SAMPLE_TRACK).unwrap();
    let combo: ZincComboDefinition = serde_saphyr::from_str(SAMPLE_COMBO_CLASSES).unwrap();
    assert_eq!(track.resolved_id(Path::new("so1.yaml")).unwrap(), "so1");
    assert_eq!(
        combo
            .resolved_id(Path::new("south-city-classic.yaml"))
            .unwrap(),
        "south-city-classic"
    );
    validate(
        &[SourceVehicles {
            source: "vehicles.yaml".into(),
            definition: vehicles,
        }],
        &[SourceTrack {
            source: "so1.yaml".into(),
            definition: track,
        }],
        &[SourceCombo {
            source: "south-city-classic.yaml".into(),
            definition: combo,
        }],
    )
    .unwrap();
}

#[test]
fn rejects_invalid_definitions() {
    for yaml in [
        "classes: []\n",
        "classes:\n  - name: TBO\n    vehicles:\n      - vehicle: XRT\n        points_required: 2\n",
        "classes:\n  - name: Starter\n    vehicles:\n      - vehicle: UF1\n        points_required: 0\n      - vehicle: UF1\n        points_required: 1\n",
        "classes:\n  - name: Starter\n    vehicles: []\n",
        "classes:\n  - name: Starter\n    vehicles:\n      - vehicle: UF1\n        points_required: 0\n  - name: starter\n    vehicles:\n      - vehicle: XFG\n        points_required: 0\n",
    ] {
        let def: ZincVehiclesDefinition = serde_saphyr::from_str(yaml).unwrap();
        assert!(
            validate(
                &[SourceVehicles {
                    source: "vehicles.yaml".into(),
                    definition: def
                }],
                &[],
                &[]
            )
            .is_err(),
            "accepted {yaml:?}"
        );
    }

    for yaml in [
        "id: Bad_Id\ntrack: bl1\nlength: { laps: 3 }\n",
        "track: bl1\nlength: { laps: 105 }\n",
        "track: bl1\nlength: { laps: 3 }\nraces: 0\n",
        "track: bl1\nlength: { laps: 3 }\nvehicles: [uf1, UF1]\n",
        "track: bl1\nlength: { laps: 3 }\nclasses: [Starter, starter]\n",
        "track: bl1\nlength: { laps: 3 }\nweight: -0.5\n",
        "track: bl1\nlength: { laps: 3 }\nmin_players: 0\n",
    ] {
        let def: ZincComboDefinition = serde_saphyr::from_str(yaml).unwrap();
        assert!(
            validate(
                &[],
                &[],
                &[SourceCombo {
                    source: "combo.yaml".into(),
                    definition: def
                }]
            )
            .is_err(),
            "accepted {yaml:?}"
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

    let vehicles = vec![SourceVehicles {
        source: "vehicles.yaml".into(),
        definition: serde_saphyr::from_str(SAMPLE_VEHICLES)?,
    }];
    let tracks = vec![SourceTrack {
        source: "so1.yaml".into(),
        definition: serde_saphyr::from_str(SAMPLE_TRACK)?,
    }];
    let combos = vec![SourceCombo {
        source: "south-city-classic.yaml".into(),
        definition: serde_saphyr::from_str(SAMPLE_COMBO_CLASSES)?,
    }];

    let tx = database.begin().await?;
    let first = apply(&tx, &vehicles, &tracks, &combos).await?;
    tx.commit().await?;
    assert!(first.vehicles_changed);
    assert_eq!(first.tracks, vec!["so1"]);
    assert_eq!(first.combos, vec!["south-city-classic"]);

    // Re-applying the same documents is a no-op.
    let tx = database.begin().await?;
    let second = apply(&tx, &vehicles, &tracks, &combos).await?;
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
    let rows = combo_vehicle::Entity::find()
        .filter(combo_vehicle::Column::ComboId.eq("south-city-classic"))
        .all(&database)
        .await?;
    assert_eq!(rows.len(), 4);
    assert!(rows.iter().any(|r| r.zinc_vehicle_id == "lx3"));
    let stored_lx3 = zinc_vehicle::Entity::find_by_id("lx3")
        .one(&database)
        .await?
        .expect("lx3 stored");
    assert_eq!(stored_lx3.class.as_deref(), Some("TB2"));
    assert_eq!(stored_lx3.min_safety_rating, Some(300));
    assert_eq!(stored_lx3.tyres.names(), ["RoadNormal", "RoadSuper"]);
    assert_eq!(stored_combo.min_safety_rating, Some(275));
    assert_eq!(stored_combo.min_players, Some(4));

    // The seeded vehicle requirement must reach the licence checks.
    let ladder = Ladder::load(&database).await?;
    let mut driver = Driver {
        points: 2,
        safety_rating: 299,
        ..Driver::default()
    };
    assert!(!driver.can_drive(&ladder, Vehicle::Lx4, Handicap::default()));
    driver.safety_rating = 300;
    assert!(driver.can_drive(&ladder, Vehicle::Lx4, Handicap::default()));
    let director_combo = stored_combo.to_director_combo(
        &stored_track,
        Some("South City Classic"),
        [Vehicle::Uf1, Vehicle::Xfg, Vehicle::Xrt, Vehicle::Lx4],
    )?;
    assert_eq!(director_combo.name.as_deref(), Some("South City Classic"));
    assert_eq!(
        director_combo.time,
        [
            TimeOfDay::Set {
                date: Some((21, Month::Mar)),
                at: Some((17, 0)),
                utc: None,
                speed: 60,
            },
            TimeOfDay::live(),
        ]
    );
    Ok(())
}
