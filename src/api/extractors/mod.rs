//! Request extractors for resolved API resources and caller credentials.

pub(crate) use lfsplanet_axum::credentials::csrf_token;
pub(crate) use lfsplanet_axum::credentials::{AuthenticatedPlayer, BrowserAuthenticatedPlayer};
pub(crate) use lfsplanet_axum::extractors::Player;
pub(crate) use lfsplanet_hotlaps_api::resolve_era;
