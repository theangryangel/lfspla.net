//! Shared chart identity and catalogue metadata used by era and spotlight responses.

use super::{tracks::TrackSummary, vehicles::VehicleSummary};
use crate::web::ApiError;
use lfsplanet_hotlaps::{
    era_slug::EraSlug,
    models::{Chart as ChartModel, Era},
};
use sea_orm::ConnectionTrait;
use serde::Serialize;
use utoipa::ToSchema;

/// An offered competition identified by its era, track and vehicle.
/// Player progress and leaderboard results belong to the surrounding response.
#[derive(Debug, Serialize, ToSchema)]
pub struct Chart {
    pub(crate) era_id: EraSlug,
    pub(crate) era_title: String,
    pub(crate) track: TrackSummary,
    pub(crate) vehicle: VehicleSummary,
}

impl Chart {
    pub fn new(
        era_id: EraSlug,
        era_title: String,
        track: TrackSummary,
        vehicle: VehicleSummary,
    ) -> Self {
        Self {
            era_id,
            era_title,
            track,
            vehicle,
        }
    }

    /// Loads catalogue metadata and attachment identities in batches for all charts, retaining input order.
    pub(crate) async fn load(
        database: &impl ConnectionTrait,
        era: &Era,
        charts: &[ChartModel],
    ) -> Result<Vec<Self>, ApiError> {
        if charts.is_empty() {
            return Ok(Vec::new());
        }
        if charts.iter().any(|chart| chart.era_id != era.id) {
            return Err(ApiError::database(sea_orm::DbErr::Type(
                "chart belongs to another era".into(),
            )));
        }
        let (tracks, vehicles) = tokio::try_join!(
            TrackSummary::load_by_ids(database, charts.iter().map(|chart| chart.track_id)),
            VehicleSummary::load_by_ids(database, charts.iter().map(|chart| chart.vehicle_id)),
        )?;
        charts
            .iter()
            .map(|chart| {
                let track = tracks.get(&chart.track_id).ok_or_else(|| {
                    ApiError::database(sea_orm::DbErr::RecordNotFound("chart track missing".into()))
                })?;
                let vehicle = vehicles.get(&chart.vehicle_id).ok_or_else(|| {
                    ApiError::database(sea_orm::DbErr::RecordNotFound(
                        "chart vehicle missing".into(),
                    ))
                })?;
                Ok(Self::new(
                    era.slug.clone(),
                    era.title.clone(),
                    track.clone(),
                    vehicle.clone(),
                ))
            })
            .collect()
    }

    pub(crate) async fn load_one(
        database: &impl ConnectionTrait,
        era: &Era,
        chart: &ChartModel,
    ) -> Result<Self, ApiError> {
        Self::load(database, era, std::slice::from_ref(chart))
            .await?
            .pop()
            .ok_or_else(|| {
                ApiError::database(sea_orm::DbErr::RecordNotFound("chart missing".into()))
            })
    }
}
