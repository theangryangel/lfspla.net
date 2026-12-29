//! Shared Axum extractors, errors, pagination, auth, patch semantics, and response DTOs.

pub mod attachments;
pub mod credentials;
pub mod error;
pub mod extractors;
pub mod pagination;
pub mod patch;
pub mod summaries;

pub use error::{ApiError, ErrorResponse};
pub use pagination::{ListResponse, PER_PAGE, PaginatedResponse, Pagination, PaginationQuery};
pub use patch::Patch;
pub use summaries::{
    CodeNameSummary, PlayerSummary, TeamSummary, TrackLocationSummary, TrackSummary, VehicleSummary,
};

use axum::http::StatusCode;
use insim_core::vehicle::Vehicle;

/// Parses a canonical vehicle code, rejecting LFS's infallible `Unknown` sentinel.
pub fn parse_known_vehicle(code: &str) -> Result<Vehicle, ApiError> {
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
