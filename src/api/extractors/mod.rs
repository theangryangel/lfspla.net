//! Request extractors for resolved API resources and caller credentials.

pub(crate) use lfsplanet_api_core::credentials::{
    AuthenticatedPlayer, BrowserAuthenticatedPlayer, browser_player, csrf_token, login,
    reset_csrf_token, secrets_match, verify_csrf,
};
pub(crate) use lfsplanet_api_core::extractors::Player;
pub(crate) use lfsplanet_api_hotlaps::resolve_era;
