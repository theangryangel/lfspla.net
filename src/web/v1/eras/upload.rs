//! SPR uploads to a chosen era.
//!
//! The replay version must match the era. Version ranges cannot overlap,
//! so a replay can match at most one era.

use crate::web::{
    ApiError, ApiResult, ErrorResponse, WebState, extractors as extract,
    extractors::AuthenticatedPlayer, v1::hotlaps::response::Hotlap,
};
use axum::{
    Json,
    body::Bytes,
    extract::{DefaultBodyLimit, Multipart, State},
    http::{StatusCode, header},
    response::IntoResponse,
};
use insim_core::game_version::GameVersion;
use lfsplanet_hotlaps::{
    models::{Era, hotlap::InsertError},
    spr_filename::SprFilename,
};
use serde_json::json;
use utoipa_axum::{router::OpenApiRouter, routes};
// The request limit includes multipart boundaries and headers; the file itself
// is checked separately against the configured file limit while it is extracted.
const MULTIPART_OVERHEAD_BYTES: usize = 64 * 1024;

/// Builds the era-scoped upload route.
///
/// The body limit is scoped to this one route: every other era endpoint is a
/// small GET, for which axum's own default is the right limit.
pub(super) fn router(max_spr_upload_bytes: usize) -> OpenApiRouter<WebState> {
    OpenApiRouter::new()
        .routes(routes!(upload))
        .layer(DefaultBodyLimit::max(
            max_spr_upload_bytes.saturating_add(MULTIPART_OVERHEAD_BYTES),
        ))
}

#[derive(Debug)]
struct UploadedSpr {
    filename: SprFilename,
    bytes: Bytes,
}

#[derive(utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
#[allow(dead_code, reason = "describes the multipart body extracted by axum")]
struct UploadHotlapForm {
    /// Non-empty SPR file with a safe `.spr` filename.
    #[schema(value_type = String, format = Binary)]
    spr: Vec<u8>,
}

#[utoipa::path(
    post,
    path = "/api/v1/eras/{era}/hotlaps",
    operation_id = "upload_hotlap",
    tag = "hotlaps",
    security(
        ("cookie_session" = []),
        ("personal_access_token" = [])
    ),
    params(
        ("era" = String, Path, description = "Era the replay is claimed to belong to"),
        ("X-CSRF-Token" = String, Header, description = "Required with cookie-session authentication")
    ),
    request_body(
        content = inline(UploadHotlapForm),
        content_type = "multipart/form-data"
    ),
    responses(
        (status = 202, description = "Hotlap created and awaiting delayed validation", body = Hotlap,
            headers(("Location" = String, description = "The created hotlap resource"))),
        (status = 400, description = "Invalid multipart upload", body = ErrorResponse),
        (status = 401, description = "Authentication required", body = ErrorResponse),
        (status = 403, description = "CSRF token invalid, uploads are banned, or replay belongs to another player", body = ErrorResponse),
        (status = 404, description = "Era was not found", body = ErrorResponse),
        (status = 409, description = "Era is closed, replay has already been submitted, or its claimed time does not beat the current personal best", body = ErrorResponse),
        (status = 429, description = "Player already has the maximum number of hotlaps awaiting processing", body = ErrorResponse),
        (status = 503, description = "Uploads are temporarily paused", body = ErrorResponse),
        (status = 413, description = "Upload exceeds the size limit", body = ErrorResponse),
        (status = 422, description = "SPR metadata is invalid, or the replay does not belong to this era", body = ErrorResponse)
    )
)]
#[allow(
    clippy::too_many_lines,
    reason = "a single validation pipeline whose order is the contract"
)]
pub(crate) async fn upload(
    extract::Era(era): extract::Era,
    State(state): State<WebState>,
    AuthenticatedPlayer(player): AuthenticatedPlayer,
    multipart: Multipart,
) -> ApiResult<impl IntoResponse> {
    if !state.hotlaps.allow_uploads {
        return Err(ApiError::new(
            axum::http::StatusCode::SERVICE_UNAVAILABLE,
            "uploads_paused",
            "Hotlap uploads are temporarily paused. Please try again later.",
        ));
    }
    if player.deny_uploads {
        return Err(ApiError::uploads_banned());
    }
    // Refused before the body is read: an archived era cannot take a replay
    // however good it is, so there is no reason to transfer one.
    if !era.is_open() {
        return Err(era_closed(&era));
    }

    // This inexpensive pre-check avoids reading and parsing a multipart body
    // for the common full-queue case. `insert` repeats the check while holding
    // a player-row lock, which is the authoritative concurrency-safe check.
    let outstanding =
        lfsplanet_hotlaps::models::Hotlap::count_outstanding(&state.database, player.id).await?;
    let max_queued = state.hotlaps.max_queued_per_player.get();
    if outstanding >= max_queued {
        return Err(ApiError::hotlap_queue_full(outstanding, max_queued));
    }

    let upload = spr_field(multipart, state.hotlaps.max_spr_upload_bytes()).await?;
    let hotlap = lfsplanet_hotlaps::services::submit_hotlap::submit(
        &state.database,
        state.object_store.as_ref(),
        &state.hotlaps,
        &era,
        &player,
        &upload.filename,
        upload.bytes,
    )
    .await
    .map_err(|error| submission_error(error, &era))?;

    let attachments = crate::web::v1::hotlaps::load_for_hotlaps(&state.database, [&hotlap]).await?;
    let location = format!("/api/v1/hotlaps/{}", hotlap.id);
    Ok((
        StatusCode::ACCEPTED,
        [(header::LOCATION, location)],
        Json(Hotlap::new(&hotlap, &era, player.into(), &attachments).with_submission(&hotlap)),
    ))
}

fn era_closed(era: &Era) -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        "era_closed",
        format!("{} is closed to new submissions", era.title),
    )
}

/// Reports a version mismatch. Includes the matching era, if found,
/// so the client can retry there.
fn wrong_era(era: &Era, version: &GameVersion, accepting: Option<Box<Era>>) -> ApiError {
    match accepting {
        Some(other) => ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "wrong_era",
            format!(
                "This replay was recorded with LFS {version}, which {} does not accept ({}). Upload it to {} instead.",
                era.title, era.version_requirement, other.title
            ),
        )
        .with_details(json!({
            "era_id": other.slug,
            "era_title": other.title,
            "game_version": version.to_string(),
        })),
        None => ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "unsupported_game_version",
            format!(
                "This replay was recorded with LFS {version}, which no era accepts ({} accepts {}).",
                era.title, era.version_requirement
            ),
        ),
    }
}

fn submission_error(
    error: lfsplanet_hotlaps::services::submit_hotlap::SubmitError,
    era: &Era,
) -> ApiError {
    use lfsplanet_hotlaps::services::submit_hotlap::SubmitError;
    match error {
        SubmitError::TestDrive => ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "test_drive_replay",
            "Replays recorded using Test Drive cannot be submitted as hotlaps.",
        ),
        SubmitError::InvalidSpr => ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_spr",
            "The uploaded file does not have a valid SPR header",
        ),
        SubmitError::WrongEra { version, accepting } => wrong_era(era, &version, accepting),
        SubmitError::UnsupportedTrack => ApiError::unsupported_track(),
        SubmitError::UnsupportedCombination => ApiError::unsupported_combination(),
        SubmitError::ReplayUsernameMismatch => ApiError::new(
            StatusCode::FORBIDDEN,
            "replay_username_mismatch",
            "The replay belongs to a different LFS account",
        ),
        SubmitError::MissingLapTime => ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "missing_lap_time",
            "The SPR header does not contain a lap time",
        ),
        SubmitError::NotFasterThanPersonalBest { personal_best_ms } => ApiError::new(
            StatusCode::CONFLICT,
            "not_faster_than_personal_best",
            "This replay must be faster than your current personal best for this combination.",
        )
        .with_details(json!({ "personal_best_ms": personal_best_ms })),
        SubmitError::Database(error) => ApiError::database(error),
        SubmitError::Attachment(error) => ApiError::internal(&error, "attachment storage"),
        SubmitError::Admission(error) => match error {
            InsertError::QueueFull { outstanding, limit } => {
                ApiError::hotlap_queue_full(outstanding, limit)
            }
            InsertError::Duplicate => ApiError::new(
                StatusCode::CONFLICT,
                "duplicate_replay",
                "This replay has already been submitted",
            ),
            InsertError::Database(error) => ApiError::database(error),
            InsertError::UnsupportedCombination => ApiError::unsupported_combination(),
            InsertError::EraClosed => era_closed(era),
            InsertError::WrongEra => ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "wrong_era",
                "The era no longer accepts this replay version. Refresh the era catalogue and try again.",
            ),
            InsertError::UploadsBanned => ApiError::uploads_banned(),
        },
    }
}

async fn spr_field(
    mut multipart: Multipart,
    max_spr_upload_bytes: usize,
) -> Result<UploadedSpr, ApiError> {
    let mut spr = None;
    while let Some(field) = multipart.next_field().await.map_err(|error| {
        tracing::debug!(?error, "invalid multipart upload");
        ApiError::invalid_upload("The upload must contain one SPR file field")
    })? {
        if field.name() != Some("spr") || spr.is_some() {
            return Err(ApiError::invalid_upload(
                "The upload must contain one SPR file field",
            ));
        }
        let filename = field
            .file_name()
            .ok_or_else(|| ApiError::invalid_upload("The SPR field must include a filename"))?
            .parse::<SprFilename>()
            .map_err(|error| ApiError::invalid_upload(error.message()))?;
        let bytes = field.bytes().await.map_err(|error| {
            tracing::debug!(?error, "could not read multipart SPR field");
            ApiError::invalid_upload("The SPR upload could not be read")
        })?;
        if bytes.len() > max_spr_upload_bytes {
            return Err(ApiError::new(
                StatusCode::PAYLOAD_TOO_LARGE,
                "spr_upload_too_large",
                "The SPR file exceeds the upload size limit",
            ));
        }
        spr = Some(UploadedSpr { filename, bytes });
    }

    spr.filter(|upload| !upload.bytes.is_empty())
        .ok_or_else(|| ApiError::invalid_upload("The SPR upload must not be empty"))
}
