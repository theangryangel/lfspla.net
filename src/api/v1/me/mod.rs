//! Resources belonging to the currently authenticated player.

mod personal_access_tokens;
mod webhook_notifications;
mod webhooks;

use crate::api::{
    ApiError, ApiState, ErrorResponse,
    extractors::{AuthenticatedPlayer, BrowserAuthenticatedPlayer, csrf_token},
    patch::Patch,
    v1::PlayerSummary,
};
use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode, header},
};
use celes::Country;
use lfsplanet_core::{country::CountryCode, models::player::ProfileLinks};
use lfsplanet_country_ext::{CountryFlagsExt, FlagCode};

use serde::{Deserialize, Serialize};
use tower_sessions::Session;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

/// Stable authentication-state envelope returned to the frontend.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct MeResponse {
    /// Whether a current player was found.
    authenticated: bool,
    /// Current player, or null when logged out.
    #[schema(required)]
    player: Option<PlayerSummary>,
    /// Owner-managed public links; null when logged out.
    #[schema(required)]
    profile_links: Option<ProfileLinks>,
    /// Token required in `X-CSRF-Token` for state-changing requests. Empty
    /// when logged out, because every such request requires authentication.
    csrf_token: String,
    /// Whether immediate hotlap validation is enabled for testing.
    allow_test_validation: bool,
    /// Whether the current account may submit hotlap uploads.
    allow_uploads: bool,
    /// Optional plain-text site notice; null hides the banner.
    #[schema(required)]
    site_notice: Option<String>,
    /// Optional LFS join URL (e.g. `lfs://join=...`) for the ZINC server.
    #[schema(required)]
    zinc_join_url: Option<String>,
    /// Maximum accepted size of one uploaded SPR replay, in bytes.
    max_spr_upload_bytes: usize,
}

/// Editable personal profile fields.
#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct UpdateMeRequest {
    /// ISO 3166-1 alpha-2 nation code, or null to leave the nation unset.
    #[serde(default)]
    #[schema(value_type = Option<String>)]
    country_code: Patch<String>,
    /// FlagCDN code. Null uses the country flag; omitted keeps the current choice.
    #[serde(default)]
    #[schema(value_type = Option<String>)]
    flag_code: Patch<String>,
    /// Public links. Omitted preserves links; an empty object clears them.
    profile_links: Option<ProfileLinks>,
}

pub(super) fn router() -> OpenApiRouter<ApiState> {
    OpenApiRouter::new()
        .routes(routes!(get))
        .routes(routes!(update))
        .routes(routes!(personal_access_tokens::list))
        .routes(routes!(personal_access_tokens::create))
        .routes(routes!(personal_access_tokens::revoke))
        .routes(routes!(webhooks::list))
        .routes(routes!(webhook_notifications::list))
        .routes(routes!(webhooks::options))
        .routes(routes!(webhooks::create))
        .routes(routes!(webhooks::update))
        .routes(routes!(webhooks::remove))
}

/// Returns ordinary logged-in or logged-out frontend state.
#[utoipa::path(
    get,
    path = "/api/v1/me",
    tag = "authentication",
    responses((status = 200, description = "Current authentication and frontend state", body = MeResponse))
)]
pub(crate) async fn get(
    State(state): State<ApiState>,
    headers: HeaderMap,
    player: Option<AuthenticatedPlayer>,
    session: Session,
) -> Result<Json<MeResponse>, ApiError> {
    let player = player.map(|AuthenticatedPlayer(player)| player);
    let issue_csrf_token = !headers.contains_key(header::AUTHORIZATION);
    let allow_uploads =
        state.hotlaps.allow_uploads && player.as_ref().is_some_and(|player| !player.deny_uploads);
    let profile_links = player.as_ref().map(|player| player.profile_links.clone());
    let player = player.map(PlayerSummary::from);
    // Every route that verifies a CSRF token also requires an authenticated
    // player, so a token issued to an anonymous caller could never authorise
    // anything. Minting one would persist a session row for every logged-out
    // visitor.
    let csrf_token = if player.is_some() && issue_csrf_token {
        csrf_token(&session).await?
    } else {
        String::new()
    };

    Ok(Json(MeResponse {
        profile_links,
        authenticated: player.is_some(),
        player,
        csrf_token,
        allow_test_validation: state.hotlaps.allow_test_validation,
        allow_uploads,
        site_notice: non_empty(state.site_notice.as_deref()),
        zinc_join_url: non_empty(state.zinc_join_url.as_deref()),
        max_spr_upload_bytes: state.hotlaps.max_spr_upload_bytes(),
    }))
}

/// Updates editable fields for the authenticated player.
#[utoipa::path(
    patch,
    path = "/api/v1/me",
    tag = "authentication",
    security(("cookie_session" = [])),
    params(("X-CSRF-Token" = String, Header, description = "Session CSRF token")),
    request_body = UpdateMeRequest,
    responses(
        (status = 200, description = "Updated authenticated player", body = PlayerSummary),
        (status = 400, description = "Invalid country, display flag, or public links", body = ErrorResponse),
        (status = 401, description = "Browser authentication required", body = ErrorResponse),
        (status = 403, description = "CSRF token missing or invalid", body = ErrorResponse)
    )
)]
pub(crate) async fn update(
    State(state): State<ApiState>,
    BrowserAuthenticatedPlayer(player): BrowserAuthenticatedPlayer,
    Json(request): Json<UpdateMeRequest>,
) -> Result<Json<PlayerSummary>, ApiError> {
    let profile_links = request.resolve_links(player.profile_links.clone())?;
    let (country_code, flag_code) =
        request.resolve(player.country_code.map(|code| code.0), player.flag_code)?;
    let updated = player
        .update_preferences(
            &state.database,
            country_code.map(CountryCode),
            flag_code,
            profile_links,
        )
        .await?;
    tracing::info!(
        player_id = updated.id,
        country_code = updated
            .country_code
            .map_or("unset", |country| country.as_str()),
        "personal profile updated"
    );
    Ok(Json(updated.into()))
}

fn non_empty(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

impl UpdateMeRequest {
    fn resolve_links(&self, current: ProfileLinks) -> Result<ProfileLinks, ApiError> {
        self.profile_links
            .clone()
            .unwrap_or(current)
            .validate()
            .map_err(|message| {
                ApiError::new(StatusCode::BAD_REQUEST, "invalid_profile_links", message)
            })
    }

    fn resolve(
        self,
        current_country: Option<Country>,
        current_flag: Option<FlagCode>,
    ) -> Result<(Option<Country>, Option<FlagCode>), ApiError> {
        let country_code = match self.country_code {
            Patch::Keep => current_country,
            Patch::Clear => None,
            Patch::Set(code) => Some(
                Country::from_alpha2(code.trim().to_ascii_uppercase()).map_err(|_| {
                    ApiError::new(
                        StatusCode::BAD_REQUEST,
                        "invalid_country_code",
                        "Choose a valid country code",
                    )
                })?,
            ),
        };
        let flag_code = match self.flag_code {
            Patch::Set(code) => {
                let flag = FlagCode::parse(&code)
                    .filter(|flag| country_code.is_some_and(|country| country.allows_flag(*flag)))
                    .ok_or_else(|| {
                        ApiError::new(
                            StatusCode::BAD_REQUEST,
                            "invalid_flag_code",
                            "Choose a flag for your country",
                        )
                    })?;
                Some(flag)
            }
            Patch::Clear => None,
            Patch::Keep => current_flag
                .filter(|flag| country_code.is_some_and(|country| country.allows_flag(*flag))),
        };
        Ok((country_code, flag_code))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn anonymous_frontend_state_includes_notice_and_global_upload_policy() {
        for (notice, expected) in [
            (None, None),
            (Some("  "), None),
            (Some("  Test site <notice>  "), Some("Test site <notice>")),
        ] {
            for allow_uploads in [true, false] {
                let state = ApiState {
                    hotlaps: crate::settings::HotlapSettings {
                        allow_uploads,
                        ..Default::default()
                    },
                    site_notice: notice.map(str::to_owned),
                    ..ApiState::for_tests(sea_orm::DatabaseConnection::default())
                };
                let session = Session::new(
                    None,
                    std::sync::Arc::new(tower_sessions::MemoryStore::default()),
                    None,
                );
                let Json(response) = get(State(state), HeaderMap::new(), None, session.clone())
                    .await
                    .unwrap();
                assert_eq!(response.site_notice.as_deref(), expected);
                assert!(!response.allow_uploads);
                assert!(!response.authenticated);
                assert_eq!(response.csrf_token, "");
                assert!(session.is_empty().await);
            }
        }
    }

    fn parse(value: serde_json::Value) -> UpdateMeRequest {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn profile_patch_semantics_and_flag_validation() {
        let current = ProfileLinks {
            twitch_channel: Some("driver".into()),
            ..Default::default()
        };
        assert_eq!(
            parse(json!({"country_code": "GB"}))
                .resolve_links(current.clone())
                .unwrap(),
            current
        );
        assert_eq!(
            parse(json!({"profile_links": {}}))
                .resolve_links(current.clone())
                .unwrap(),
            ProfileLinks::default()
        );
        assert!(
            parse(json!({"profile_links": {"website_url": "javascript:alert(1)"}}))
                .resolve_links(current)
                .is_err()
        );

        let gb = Some(Country::from_alpha2("GB").unwrap());
        let sct = FlagCode::parse("gb-sct");
        assert_eq!(parse(json!({})).resolve(gb, sct).unwrap(), (gb, sct));
        assert_eq!(
            parse(json!({"flag_code": null})).resolve(gb, sct).unwrap(),
            (gb, None)
        );
        assert_eq!(
            parse(json!({"country_code": null}))
                .resolve(gb, sct)
                .unwrap(),
            (None, None)
        );

        // Changing country clears disallowed flags but keeps global ones.
        for (old_flag, expected) in [("gb-sct", None), ("un", FlagCode::parse("un"))] {
            let (country, flag) = parse(json!({"country_code": "NO"}))
                .resolve(gb, FlagCode::parse(old_flag))
                .unwrap();
            assert_eq!((country.unwrap().alpha2, flag), ("NO", expected));
        }

        for invalid in [
            json!({"country_code": "US", "flag_code": "gb-sct"}),
            json!({"country_code": "US", "flag_code": "eu"}),
            json!({"country_code": "GB", "flag_code": "eu"}),
            json!({"flag_code": "eu"}),
            json!({"country_code": "GB", "flag_code": "invalid"}),
            json!({"country_code": "invalid"}),
        ] {
            assert!(parse(invalid).resolve(None, None).is_err());
        }
        let (country, flag) = parse(json!({"country_code": "gb", "flag_code": "GB-SCT"}))
            .resolve(None, None)
            .unwrap();
        assert_eq!(
            (country.unwrap().alpha2, flag.map(FlagCode::as_str)),
            ("GB", Some("gb-sct"))
        );
    }
}
