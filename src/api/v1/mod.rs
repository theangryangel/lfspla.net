//! Version 1 HTTP routes and boundary models.

pub mod community_cards;
pub mod events;
pub mod me;
pub mod player_comparison;
pub mod players;
pub mod queue;
pub mod stats;

use crate::api::ApiState;
pub(crate) use lfsplanet_axum::{PlayerSummary, parse_known_vehicle};
use utoipa_axum::router::OpenApiRouter;

/// Builds the version 1 API routes.
pub(crate) fn router() -> OpenApiRouter<ApiState> {
    OpenApiRouter::new()
        .merge(community_cards::router())
        .merge(events::router())
        .merge(me::router())
        .merge(players::router())
        .merge(queue::router())
        .merge(stats::router())
        .merge(player_comparison::router())
}
