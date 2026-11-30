//! Version 1 HTTP routes and boundary models.

pub mod attachments;
pub mod community_cards;
pub mod countries;
pub mod eras;
pub mod events;
pub mod hotlaps;
pub mod me;
pub mod player_comparison;
pub mod players;
pub mod stats;
pub mod teams;
pub mod track_locations;
pub mod tracks;
pub mod vehicles;
pub mod zinc;

use crate::api::{ApiError, ApiState};
use axum::http::StatusCode;
use insim_core::vehicle::Vehicle;
use serde::Serialize;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;

/// Parses a canonical vehicle code, rejecting LFS's infallible `Unknown` sentinel.
pub(crate) fn parse_known_vehicle(code: &str) -> Result<Vehicle, ApiError> {
    let vehicle = code
        .to_ascii_uppercase()
        .parse::<Vehicle>()
        .expect("insim_core vehicle parsing is infallible");
    if vehicle == Vehicle::Unknown {
        Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "invalid_vehicle",
            "The vehicle code is invalid",
        ))
    } else {
        Ok(vehicle)
    }
}

/// Public player details shared by API responses.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct PlayerSummary {
    pub id: i64,
    pub lfs_username: String,
    pub display_name: String,
    #[schema(example = "GB", required)]
    pub country_code: Option<String>,
    #[schema(example = "gb-sct", required)]
    pub flag_code: Option<String>,
}

impl From<lfsplanet_core::models::Player> for PlayerSummary {
    fn from(player: lfsplanet_core::models::Player) -> Self {
        Self {
            id: player.id,
            flag_code: player.flag_code.map(|code| code.as_str().to_owned()),
            lfs_username: player.lfs_username,
            display_name: player.display_name,
            country_code: player
                .country_code
                .map(|country_code| country_code.as_str().to_owned()),
        }
    }
}

/// Builds the version 1 API routes.
pub(crate) fn router(max_spr_upload_bytes: usize) -> OpenApiRouter<ApiState> {
    OpenApiRouter::new()
        .merge(attachments::router())
        .merge(countries::router())
        .merge(community_cards::router())
        .merge(eras::router(max_spr_upload_bytes))
        .merge(events::router())
        .merge(hotlaps::router())
        .merge(me::router())
        .merge(players::router())
        .merge(stats::router())
        .merge(teams::router())
        .merge(track_locations::router())
        .merge(tracks::router())
        .merge(vehicles::router())
        .merge(player_comparison::router())
        .merge(zinc::router())
}
