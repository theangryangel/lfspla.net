//! Shared summary DTOs used across API v1 domain crates.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use lfsplanet_core::{
    country::{CountryCode, FlagCode},
    models::{
        Track as TrackRecord, TrackLocation, Vehicle as VehicleRecord, player, team, track, vehicle,
    },
    track_id::TrackId,
    vehicle_id::VehicleId,
};
use sea_orm::{ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter};
use serde::Serialize;
use utoipa::ToSchema;

use crate::web::{ApiError, attachments, attachments::Attachment};

/// Public player details shared by API responses.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlayerSummary {
    pub id: i64,
    pub lfs_username: String,
    pub display_name: String,
    #[schema(example = "GB", required)]
    pub country_code: Option<CountryCode>,
    #[schema(example = "gb-sct", required)]
    pub flag_code: Option<FlagCode>,
}

impl PlayerSummary {
    pub async fn load_by_ids(
        database: &impl ConnectionTrait,
        ids: impl IntoIterator<Item = i64>,
    ) -> Result<HashMap<i64, Self>, ApiError> {
        let ids: Vec<i64> = ids
            .into_iter()
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        Ok(player::Entity::find()
            .filter(player::Column::Id.is_in(ids))
            .all(database)
            .await?
            .into_iter()
            .map(|player| (player.id, player.into()))
            .collect())
    }
}

impl From<lfsplanet_core::models::Player> for PlayerSummary {
    fn from(player: lfsplanet_core::models::Player) -> Self {
        Self {
            id: player.id,
            flag_code: player.flag_code,
            lfs_username: player.lfs_username,
            display_name: player.display_name,
            country_code: player.country_code,
        }
    }
}

/// A catalogue code and display name. Country codes are ISO alpha-2; flag codes identify display flags.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct CodeNameSummary {
    pub code: Cow<'static, str>,
    pub name: Cow<'static, str>,
}

impl CodeNameSummary {
    pub fn new(code: impl Into<Cow<'static, str>>, name: impl Into<Cow<'static, str>>) -> Self {
        Self {
            code: code.into(),
            name: name.into(),
        }
    }

    /// Matches the country code or name literally.
    pub fn matches(&self, search: &str) -> bool {
        search.is_empty()
            || self.code.to_lowercase().contains(search)
            || self.name.to_lowercase().contains(search)
    }
}

impl From<CountryCode> for CodeNameSummary {
    fn from(code: CountryCode) -> Self {
        Self::new(code.0.alpha2, code.0.long_name)
    }
}

/// Public team summary shared across directory and standings endpoints.
#[derive(Debug, Serialize, ToSchema)]
pub struct TeamSummary {
    pub id: i64,
    pub name: String,
    #[schema(required)]
    pub tag: Option<String>,
    #[schema(required)]
    pub description: Option<String>,
    #[schema(required)]
    pub website_url: Option<String>,
    pub tags: Vec<team::Tag>,
    pub accepts_applications: bool,
    pub status: team::Status,
    pub member_count: i64,
}

impl TeamSummary {
    pub fn new(team: team::Model, member_count: i64) -> Self {
        Self {
            id: team.id,
            name: team.name,
            tag: team.tag,
            description: team.description,
            website_url: team.website_url,
            tags: team.tags.0,
            accepts_applications: team.accepts_applications,
            status: team.status,
            member_count,
        }
    }

    pub async fn load_by_ids(
        database: &impl ConnectionTrait,
        ids: impl IntoIterator<Item = i64>,
    ) -> Result<HashMap<i64, Self>, ApiError> {
        let ids: Vec<i64> = ids.into_iter().collect();
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let teams = team::Entity::find()
            .filter(team::Column::Id.is_in(ids))
            .all(database)
            .await?;
        let counts = team::Model::member_counts(database, teams.iter().map(|t| t.id)).await?;
        Ok(teams
            .into_iter()
            .map(|team| {
                let id = team.id;
                let member_count = counts.get(&id).copied().unwrap_or(0);
                (id, Self::new(team, member_count))
            })
            .collect())
    }
}

/// Stable code and display name for an LFS location.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct TrackLocationSummary {
    pub code: String,
    pub name: String,
    #[schema(required)]
    pub description: Option<String>,
    pub sequence: i32,
    #[schema(required)]
    pub image: Option<Attachment>,
}

impl TrackLocationSummary {
    pub fn find(locations: &HashMap<String, Self>, code: &str) -> Result<Self, ApiError> {
        locations.get(code).cloned().ok_or_else(|| {
            ApiError::database(sea_orm::DbErr::RecordNotFound(format!(
                "track location {code} missing"
            )))
        })
    }

    pub async fn load(database: &impl ConnectionTrait) -> Result<HashMap<String, Self>, ApiError> {
        let locations: Vec<TrackLocation> = track::location::Entity::find().all(database).await?;
        let attachments = attachments::load(
            database,
            locations
                .iter()
                .filter_map(|location| location.image_attachment_id),
        )
        .await?;
        Ok(locations
            .into_iter()
            .map(|location| {
                (
                    location.id.clone(),
                    Self::from_record(location, &attachments),
                )
            })
            .collect())
    }

    pub fn from_record(location: TrackLocation, attachments: &HashMap<i64, Attachment>) -> Self {
        Self {
            code: location.id,
            name: location.name,
            description: location.description,
            sequence: location.sequence,
            image: location
                .image_attachment_id
                .and_then(|id| attachments.get(&id).cloned()),
        }
    }
}

/// Canonical LFS track configuration metadata.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct TrackSummary {
    pub code: String,
    pub name: String,
    pub location: TrackLocationSummary,
    pub reverse: bool,
    pub open_configuration: bool,
    pub is_drag: bool,
    pub splits: Vec<String>,
    pub clubs: Vec<track::TrackClub>,
    #[schema(required)]
    pub image: Option<Attachment>,
    #[schema(required)]
    pub outline: Option<Attachment>,
}

impl TrackSummary {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        code: lfsplanet_core::track_id::TrackId,
        name: String,
        location: TrackLocationSummary,
        reverse: bool,
        open_configuration: bool,
        is_drag: bool,
        splits: Vec<String>,
        clubs: Vec<track::TrackClub>,
        image: Option<Attachment>,
        outline: Option<Attachment>,
    ) -> Self {
        Self {
            code: code.to_string(),
            name,
            location,
            reverse,
            open_configuration,
            is_drag,
            splits,
            clubs,
            image,
            outline,
        }
    }

    pub fn from_record(
        track: TrackRecord,
        attachments: &HashMap<i64, Attachment>,
        locations: &HashMap<String, TrackLocationSummary>,
    ) -> Result<Self, ApiError> {
        Ok(Self::new(
            track.id,
            track.name,
            TrackLocationSummary::find(locations, &track.location)?,
            track.reverse,
            track.open_configuration,
            track.is_drag,
            track.splits.0,
            track.clubs.0,
            track
                .image_attachment_id
                .and_then(|id| attachments.get(&id).cloned()),
            track
                .outline_attachment_id
                .and_then(|id| attachments.get(&id).cloned()),
        ))
    }

    pub async fn load_by_ids(
        database: &impl ConnectionTrait,
        ids: impl IntoIterator<Item = TrackId>,
    ) -> Result<HashMap<TrackId, Self>, ApiError> {
        let ids: Vec<TrackId> = ids
            .into_iter()
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let tracks = track::Entity::find()
            .filter(track::Column::Id.is_in(ids))
            .all(database)
            .await?;
        if tracks.is_empty() {
            return Ok(HashMap::new());
        }
        let attachments = attachments::load(
            database,
            tracks
                .iter()
                .flat_map(|track| [track.image_attachment_id, track.outline_attachment_id])
                .flatten(),
        )
        .await?;
        let locations = TrackLocationSummary::load(database).await?;
        tracks
            .into_iter()
            .map(|track| {
                Ok((
                    track.id,
                    Self::from_record(track, &attachments, &locations)?,
                ))
            })
            .collect()
    }
}

/// Metadata for one canonical Live for Speed vehicle.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct VehicleSummary {
    pub code: String,
    pub name: String,
    pub license: String,
    /// Vehicle category for standard cars and synced mods, when known.
    #[schema(required)]
    pub class: Option<lfsplanet_lfs_net_api::VehicleClass>,
    /// Driven wheels for standard cars and synced mods, when known.
    #[schema(required)]
    pub drive: Option<lfsplanet_lfs_net_api::Drivetrain>,
    /// Stored vehicle image, when available.
    #[schema(required)]
    pub image: Option<Attachment>,
}

impl VehicleSummary {
    pub fn new(
        code: lfsplanet_core::vehicle_id::VehicleId,
        name: String,
        license: String,
        class: Option<lfsplanet_lfs_net_api::VehicleClass>,
        drive: Option<lfsplanet_lfs_net_api::Drivetrain>,
        image: Option<Attachment>,
    ) -> Self {
        Self {
            image,
            code: code.to_string(),
            name,
            license,
            class,
            drive,
        }
    }

    pub fn from_record(vehicle: VehicleRecord, attachments: &HashMap<i64, Attachment>) -> Self {
        let image = vehicle
            .available
            .then(|| {
                vehicle
                    .image_attachment_id
                    .and_then(|id| attachments.get(&id).cloned())
            })
            .flatten();
        Self::new(
            vehicle.id,
            vehicle.name,
            vehicle.license,
            vehicle.class,
            vehicle.drive,
            image,
        )
    }

    pub async fn load_by_ids(
        database: &impl ConnectionTrait,
        ids: impl IntoIterator<Item = VehicleId>,
    ) -> Result<HashMap<VehicleId, Self>, ApiError> {
        let ids: Vec<VehicleId> = ids
            .into_iter()
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let vehicles = vehicle::Entity::find()
            .filter(vehicle::Column::Id.is_in(ids))
            .all(database)
            .await?;
        if vehicles.is_empty() {
            return Ok(HashMap::new());
        }
        let attachments = attachments::load(
            database,
            vehicles
                .iter()
                .filter_map(|vehicle| vehicle.image_attachment_id),
        )
        .await?;
        Ok(vehicles
            .into_iter()
            .map(|vehicle| (vehicle.id, Self::from_record(vehicle, &attachments)))
            .collect())
    }
}
