//! Version 1 HTTP routes and boundary models.

pub mod attachments;
pub mod community_cards;
pub mod countries;
pub mod events;
pub mod me;
pub mod player_comparison;
pub mod players;
pub mod queue;
pub mod stats;
pub mod teams;
pub mod track_locations;
pub mod tracks;
pub mod vehicles;

use crate::api::ApiState;
pub(crate) use lfsplanet_api_core::{PlayerSummary, parse_known_vehicle};
use utoipa_axum::router::OpenApiRouter;

/// Builds the version 1 API routes.
pub(crate) fn router() -> OpenApiRouter<ApiState> {
    OpenApiRouter::new()
        .merge(attachments::router())
        .merge(countries::router())
        .merge(community_cards::router())
        .merge(events::router())
        .merge(me::router())
        .merge(players::router())
        .merge(queue::router())
        .merge(stats::router())
        .merge(teams::router())
        .merge(track_locations::router())
        .merge(tracks::router())
        .merge(vehicles::router())
        .merge(player_comparison::router())
}
