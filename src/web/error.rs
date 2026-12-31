//! Public API errors and their wire representation.

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;
use serde_json::Value;
use utoipa::ToSchema;
use validator::ValidationErrors;

/// Result alias for HTTP handlers, defaulting to a bare [`StatusCode`] response.
pub type ApiResult<T = StatusCode> = Result<T, ApiError>;

/// Result alias for JSON-returning HTTP handlers.
pub type JsonResult<T> = Result<Json<T>, ApiError>;

/// Machine-readable error envelope.
#[derive(Debug, Serialize, ToSchema)]
pub struct ErrorResponse {
    error: ErrorBody,
}

#[derive(Debug, Serialize, ToSchema)]
struct ErrorBody {
    code: &'static str,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    details: Option<Value>,
}

/// HTTP error with a stable client-facing code.
#[derive(Debug, thiserror::Error)]
#[error("{code}: {message}")]
pub struct ApiError {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
    pub details: Option<Value>,
}

// Accepts errors by value for use with `map_err`.
#[allow(
    clippy::needless_pass_by_value,
    reason = "by-value is required for point-free map_err"
)]
impl ApiError {
    /// Creates a client-facing HTTP error.
    pub fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
            details: None,
        }
    }

    #[must_use]
    pub fn with_details(mut self, details: Value) -> Self {
        self.details = Some(details);
        self
    }

    /// A failure the caller cannot act on and must not see the detail of.
    ///
    /// `what` names the failing subsystem for the log only; the response body
    /// is deliberately identical for every internal failure.
    pub fn internal(error: &dyn std::fmt::Debug, what: &'static str) -> Self {
        tracing::error!(?error, "{what} failed");
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal_error",
            "The request could not be completed",
        )
    }

    /// A missing resource, named by the noun the caller asked for.
    pub fn not_found(code: &'static str, noun: &str) -> Self {
        Self::new(StatusCode::NOT_FOUND, code, format!("{noun} was not found"))
    }

    pub fn invalid_upload(message: &'static str) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "invalid_upload", message)
    }

    pub fn unsupported_track() -> Self {
        Self::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "unsupported_track",
            "The replay's track is not available in this era",
        )
    }

    pub fn unsupported_combination() -> Self {
        Self::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "unsupported_combination",
            "The replay's track and vehicle combination is not available in this era",
        )
    }

    pub fn hotlap_queue_full(outstanding: u64, limit: u64) -> Self {
        let replay_label = if outstanding == 1 {
            "replay"
        } else {
            "replays"
        };
        Self::new(
            StatusCode::TOO_MANY_REQUESTS,
            "hotlap_queue_full",
            format!(
                "You already have {outstanding} {replay_label} awaiting processing (limit {limit}). Wait for one to finish or remove one before uploading another."
            ),
        )
    }

    pub fn uploads_banned() -> Self {
        Self::new(
            StatusCode::FORBIDDEN,
            "uploads_banned",
            "You are not permitted to upload replays",
        )
    }

    pub fn database(error: sea_orm::DbErr) -> Self {
        Self::internal(&error, "database request")
    }

    pub fn session(error: tower_sessions::session::Error) -> Self {
        Self::internal(&error, "session request")
    }

    pub fn authentication(error: impl std::fmt::Debug) -> Self {
        tracing::warn!(?error, "LFS authentication failed");
        Self::new(
            StatusCode::BAD_GATEWAY,
            "oauth_provider_error",
            "LFS authentication could not be completed",
        )
    }

    fn storage(error: &object_store::Error, message: &'static str) -> Self {
        tracing::error!(?error, "object store request failed");
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, "storage_error", message)
    }

    pub fn object_store_read(error: object_store::Error) -> Self {
        Self::storage(&error, "The attachment could not be retrieved")
    }
}

impl From<sea_orm::DbErr> for ApiError {
    fn from(error: sea_orm::DbErr) -> Self {
        Self::database(error)
    }
}

impl From<tower_sessions::session::Error> for ApiError {
    fn from(error: tower_sessions::session::Error) -> Self {
        Self::session(error)
    }
}

impl From<lfsplanet_core::models::team::TeamError> for ApiError {
    fn from(error: lfsplanet_core::models::team::TeamError) -> Self {
        use lfsplanet_core::models::team::TeamError;
        match error {
            TeamError::NotFound => Self::not_found("team_not_found", "Team"),
            TeamError::MemberNotFound => Self::not_found("team_member_not_found", "Team member"),
            TeamError::InviteNotFound => Self::not_found("team_invite_not_found", "Invitation"),
            TeamError::InviteUnavailable => {
                Self::not_found("team_invite_unavailable", "Active invitation")
            }
            TeamError::OwnerRequired => Self::new(
                StatusCode::FORBIDDEN,
                "team_owner_required",
                "Only team owners can do this",
            ),
            TeamError::LastOwner => Self::new(
                StatusCode::CONFLICT,
                "team_conflict",
                "A team must keep at least one owner. Make another member an owner first",
            ),
            TeamError::TransferToSelf => Self::new(
                StatusCode::BAD_REQUEST,
                "invalid_team",
                "Choose another team member",
            ),
            TeamError::Disbanded => Self::new(
                StatusCode::CONFLICT,
                "team_conflict",
                "Reactivate the team first",
            ),
            TeamError::Validation(errors) => errors.into(),
            TeamError::Database(error) => Self::database(error),
        }
    }
}

impl From<ValidationErrors> for ApiError {
    fn from(errors: ValidationErrors) -> Self {
        let mut details = serde_json::to_value(errors).unwrap_or_else(|error| {
            tracing::error!(?error, "validation errors could not be serialized");
            serde_json::json!({})
        });
        remove_rejected_values(&mut details);

        Self::new(
            StatusCode::BAD_REQUEST,
            "validation_error",
            "Request validation failed",
        )
        .with_details(details)
    }
}

fn remove_rejected_values(value: &mut Value) {
    match value {
        Value::Object(object) => {
            if let Some(Value::Object(params)) = object.get_mut("params") {
                params.remove("value");
            }
            for nested in object.values_mut() {
                remove_rejected_values(nested);
            }
        }
        Value::Array(values) => {
            for nested in values {
                remove_rejected_values(nested);
            }
        }
        _ => {}
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(ErrorResponse {
                error: ErrorBody {
                    code: self.code,
                    message: self.message,
                    details: self.details,
                },
            }),
        )
            .into_response()
    }
}
