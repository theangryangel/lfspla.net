//! Version 1 HTTP routes and boundary models.

pub mod attachments;
pub mod auth;
pub mod community_cards;
pub mod countries;
pub mod eras;
pub mod events;
pub mod hotlaps;
pub mod me;
pub mod players;
pub mod queue;
pub mod stats;
pub mod teams;
pub mod track_locations;
pub mod tracks;
pub mod vehicles;
pub mod zinc;

use crate::web::WebState;
use utoipa_axum::router::OpenApiRouter;

/// Builds the version 1 API routes.
pub(crate) fn router(max_spr_upload_bytes: usize) -> OpenApiRouter<WebState> {
    OpenApiRouter::new()
        .merge(attachments::router())
        .merge(auth::router())
        .merge(community_cards::router())
        .merge(countries::router())
        .merge(eras::router(max_spr_upload_bytes))
        .merge(events::router())
        .merge(hotlaps::router())
        .merge(me::router())
        .merge(players::router())
        .merge(queue::router())
        .merge(stats::router())
        .merge(teams::router())
        .merge(track_locations::router())
        .merge(tracks::router())
        .merge(vehicles::router())
        .merge(zinc::router())
}
