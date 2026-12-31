//! Synthetic tracks, vehicles, badges, and player profiles for development databases.

use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

use anyhow::{Context, ensure};
use fake::{
    Dummy, Fake, Faker,
    faker::{internet::en::Username, name::en::Name},
};
use insim_core::{track::Track, vehicle::Vehicle};
use lfsplanet_lfs_net_api::{Drivetrain, VehicleClass};
use rand::RngExt;
use sea_orm::{ConnectionTrait, DatabaseTransaction, DbBackend, Statement};
use serde_json::json;
use time::OffsetDateTime;

use crate::{
    catalogue::{tracks::TrackDefinition, vehicles::VehicleDefinition},
    models::{
        track::{TrackClub, location::canonical_code},
        vehicle::STANDARD_VEHICLES,
    },
};

const BATCH_SIZE: usize = 500;
const COUNTRIES: [&str; 12] = [
    "GB", "DE", "FR", "FI", "SE", "NL", "PL", "US", "BR", "AU", "JP", "CA",
];

/// A generated demo player persisted in the database, with synthetic skill attributes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DemoPlayer {
    pub id: i64,
    pub username: String,
    pub display_name: String,
    /// Lap pace multiplier (thousandths).
    pub pace: i64,
    pub activity: u8,
}

#[derive(Debug, Dummy)]
struct Profile {
    #[dummy(faker = "Username()")]
    username: String,
    #[dummy(faker = "Name()")]
    name: String,
    /// Lap pace multiplier (thousandths).
    #[dummy(faker = "1000..1500")]
    pace: i64,
    #[dummy(faker = "0..100")]
    activity: u8,
}

fn generate_profiles(rng: &mut impl RngExt, count: u32) -> Vec<Profile> {
    let mut usernames = HashSet::new();
    let count = usize::try_from(count).expect("player count fits in usize");
    let mut profiles = Vec::with_capacity(count);
    while profiles.len() < count {
        let profile: Profile = Faker.fake_with_rng(rng);
        if usernames.insert(profile.username.to_ascii_lowercase()) {
            profiles.push(profile);
        }
    }
    profiles
}

/// Inserts built-in canonical tracks, standard vehicles, and the demo `'all'` badge
/// inside the caller's transaction.
pub async fn seed_catalogue(transaction: &DatabaseTransaction) -> anyhow::Result<()> {
    for track in Track::ALL {
        demo_track_definition(*track)
            .apply(
                transaction,
                None,
                false,
                Path::new("demo"),
                canonical_code(*track),
            )
            .await?;
    }
    for (vehicle, _) in STANDARD_VEHICLES {
        demo_vehicle_definition(*vehicle)
            .apply(transaction, None, false, Path::new("demo"))
            .await?;
    }
    // Demo fixtures create metadata without an object store, like tracks/vehicles above.
    transaction
        .execute_raw(Statement::from_string(
            DbBackend::Postgres,
            "INSERT INTO badge (id, name, description)
             VALUES ('all', 'Demo', 'Demo ranking')
             ON CONFLICT DO NOTHING"
                .to_owned(),
        ))
        .await?;
    transaction
        .execute_raw(Statement::from_string(
            DbBackend::Postgres,
            "INSERT INTO badge_variant (badge_id, id)
             SELECT 'all', id
             FROM (VALUES ('standard'), ('gold'), ('silver'), ('bronze')) v(id)
             ON CONFLICT DO NOTHING"
                .to_owned(),
        ))
        .await?;
    Ok(())
}

/// Generates `count` synthetic players and upserts them into `player` inside `transaction`.
pub async fn upsert_players(
    transaction: &DatabaseTransaction,
    rng: &mut impl RngExt,
    count: u32,
    now: OffsetDateTime,
) -> anyhow::Result<Vec<DemoPlayer>> {
    let profiles = generate_profiles(rng, count);
    let mut players = Vec::with_capacity(profiles.len());
    tracing::info!("Creating demo players...");
    for chunk in profiles.chunks(BATCH_SIZE) {
        let payload: Vec<_> = chunk
            .iter()
            .map(|profile| {
                json!({
                    "username": profile.username,
                    "name": profile.name,
                    "country": COUNTRIES[rng.random_range(0..COUNTRIES.len())],
                })
            })
            .collect();
        let rows = transaction
            .query_all_raw(Statement::from_sql_and_values(
                DbBackend::Postgres,
                "INSERT INTO player (lfs_username, display_name, country_code, deny_auth, deny_uploads, created_at)
                 SELECT username, name, country, TRUE, TRUE, to_timestamp($2::bigint)
                 FROM jsonb_to_recordset($1) AS p(username TEXT, name TEXT, country TEXT)
                 ON CONFLICT (LOWER(lfs_username)) DO UPDATE
                 SET lfs_username = player.lfs_username
                 RETURNING id, lfs_username",
                [json!(payload).into(), (now.unix_timestamp() - 31_536_000).into()],
            ))
            .await
            .context("could not insert demo players")?
            .into_iter()
            .map(|row| {
                Ok((
                    row.try_get::<String>("", "lfs_username")?
                        .to_ascii_lowercase(),
                    row.try_get::<i64>("", "id")?,
                ))
            })
            .collect::<Result<Vec<_>, sea_orm::DbErr>>()?;
        let ids: HashMap<_, _> = rows.into_iter().collect();
        ensure!(ids.len() == chunk.len(), "demo usernames must be unique");
        players.extend(chunk.iter().map(|profile| DemoPlayer {
            id: ids[&profile.username.to_ascii_lowercase()],
            username: profile.username.clone(),
            display_name: profile.name.clone(),
            pace: profile.pace,
            activity: profile.activity,
        }));
        tracing::info!("Player IDs resolved: {}/{}", players.len(), profiles.len());
    }
    Ok(players)
}

fn demo_track_definition(id: Track) -> TrackDefinition {
    let is_drag = matches!(id, Track::Au3 | Track::Au4);
    TrackDefinition {
        id,
        is_drag,
        splits: if is_drag {
            vec!["1/8 mi".into()]
        } else {
            Vec::new()
        },
        clubs: if is_drag {
            demo_quarter_mile_clubs()
        } else {
            Vec::new()
        },
        outline: None,
        image: None,
    }
}

fn demo_quarter_mile_clubs() -> Vec<TrackClub> {
    vec![
        TrackClub {
            id: "sub-9".into(),
            label: "Sub-9s Club".into(),
            min_time_ms: None,
            max_time_ms: Some(9_000),
        },
        TrackClub {
            id: "9s".into(),
            label: "9-Second Club".into(),
            min_time_ms: Some(9_000),
            max_time_ms: Some(10_000),
        },
        TrackClub {
            id: "10s".into(),
            label: "10-Second Club".into(),
            min_time_ms: Some(10_000),
            max_time_ms: Some(11_000),
        },
        TrackClub {
            id: "11s".into(),
            label: "11-Second Club".into(),
            min_time_ms: Some(11_000),
            max_time_ms: Some(12_000),
        },
        TrackClub {
            id: "12s".into(),
            label: "12-Second Club".into(),
            min_time_ms: Some(12_000),
            max_time_ms: Some(13_000),
        },
        TrackClub {
            id: "13s".into(),
            label: "13-Second Club".into(),
            min_time_ms: Some(13_000),
            max_time_ms: Some(14_000),
        },
        TrackClub {
            id: "14s".into(),
            label: "14-Second Club".into(),
            min_time_ms: Some(14_000),
            max_time_ms: Some(15_000),
        },
    ]
}

fn demo_vehicle_definition(id: Vehicle) -> VehicleDefinition {
    let class = match id {
        Vehicle::Uf1
        | Vehicle::Xfg
        | Vehicle::Xrg
        | Vehicle::Xrt
        | Vehicle::Rb4
        | Vehicle::Fxo
        | Vehicle::Lx4
        | Vehicle::Lx6
        | Vehicle::Rac
        | Vehicle::Fz5 => Some(VehicleClass::SaloonCar),
        Vehicle::Ufr | Vehicle::Xfr | Vehicle::Fxr | Vehicle::Xrr | Vehicle::Fzr => {
            Some(VehicleClass::Gt)
        }
        Vehicle::Fbm | Vehicle::Fox | Vehicle::Fo8 => Some(VehicleClass::Formula),
        Vehicle::Mrt => Some(VehicleClass::FormulaSae),
        Vehicle::Bf1 => Some(VehicleClass::Formula1),
        _ => None,
    };
    let drive = match id {
        Vehicle::Uf1 | Vehicle::Xfg | Vehicle::Fxo | Vehicle::Ufr | Vehicle::Xfr => {
            Some(Drivetrain::FrontWheelDrive)
        }
        Vehicle::Rb4 | Vehicle::Fxr => Some(Drivetrain::AllWheelDrive),
        Vehicle::Xrg
        | Vehicle::Xrt
        | Vehicle::Lx4
        | Vehicle::Lx6
        | Vehicle::Rac
        | Vehicle::Fz5
        | Vehicle::Mrt
        | Vehicle::Fbm
        | Vehicle::Fox
        | Vehicle::Fo8
        | Vehicle::Bf1
        | Vehicle::Xrr
        | Vehicle::Fzr => Some(Drivetrain::RearWheelDrive),
        _ => None,
    };
    VehicleDefinition {
        id,
        class,
        drive,
        image: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::{SeedableRng, rngs::StdRng};

    #[test]
    fn generate_profiles_are_unique_and_deterministic() {
        let mut rng_a = StdRng::seed_from_u64(42);
        let mut rng_b = StdRng::seed_from_u64(42);
        let first = generate_profiles(&mut rng_a, 25);
        let second = generate_profiles(&mut rng_b, 25);
        assert_eq!(first.len(), 25);
        let usernames: HashSet<_> = first
            .iter()
            .map(|profile| profile.username.to_ascii_lowercase())
            .collect();
        assert_eq!(usernames.len(), 25);
        assert_eq!(
            first
                .iter()
                .map(|p| (&p.username, &p.name, p.pace, p.activity))
                .collect::<Vec<_>>(),
            second
                .iter()
                .map(|p| (&p.username, &p.name, p.pace, p.activity))
                .collect::<Vec<_>>(),
        );
    }

    #[test]
    fn demo_definitions_cover_drag_tracks_and_standard_vehicles() {
        let drag = demo_track_definition(Track::Au3);
        assert!(drag.is_drag);
        assert!(!drag.clubs.is_empty());

        let circuit = demo_track_definition(Track::Bl1);
        assert!(!circuit.is_drag);
        assert!(circuit.clubs.is_empty());

        for (vehicle, _) in STANDARD_VEHICLES {
            let def = demo_vehicle_definition(*vehicle);
            assert!(def.class.is_some(), "missing class for {vehicle}");
            assert!(def.drive.is_some(), "missing drive for {vehicle}");
        }
    }
}
