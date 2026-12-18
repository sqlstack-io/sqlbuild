//! HTTP errors name the cause when the control database is unavailable; any other error never returns database diagnostics, connection strings or credentials.

use std::error::Error;
use std::sync::Arc;

use axum::Json;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use uuid::Uuid;

use crate::api::models::{ApiErrorBody, ApiErrorCode, ErrorReply};
use crate::health::main::control_cause::control_cause;
use crate::health::models::{ControlCause, ControlTarget};
use crate::store::constants::STATEMENT_TIMEOUT;
use crate::store::errors::ControlError;

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("invalid API connection: {0}")]
    Configuration(&'static str),
    #[error("API request failed: {}", ClientError::transport_reason(.0))]
    Transport(#[from] reqwest::Error),
    #[error("API rejected the request with HTTP {0}")]
    Rejected(reqwest::StatusCode),
    /// The server answered 503 because its control database was busy, not down: the same request may succeed shortly.
    #[error("API answered HTTP 503: {reason}")]
    Busy {
        case: crate::health::models::ControlCauseCase,
        reason: String,
    },
    /// The server refused a request as invalid or conflicting and said why, naming its code, the body field and the request ID when it gave them.
    #[error("API refused the request with HTTP {status}: {reason}{}", ClientError::refusal_detail(*.code, .field.as_deref(), *.request_id))]
    Refused {
        status: reqwest::StatusCode,
        reason: String,
        code: Option<ApiErrorCode>,
        field: Option<String>,
        request_id: Option<Uuid>,
    },
}

impl ClientError {
    /// A response timeout can also be a decode error. Never print the URL or response data.
    fn transport_reason(error: &reqwest::Error) -> &'static str {
        if error.is_timeout() {
            if error.is_decode() || error.is_body() {
                return "timed out reading the response body";
            }
            return "request timed out";
        }
        if let Some(json) = error
            .source()
            .and_then(|cause| cause.downcast_ref::<serde_json::Error>())
            .filter(|_| error.is_decode())
        {
            return match json.classify() {
                serde_json::error::Category::Eof => "incomplete JSON response",
                serde_json::error::Category::Data => {
                    "JSON response did not match the expected format"
                }
                _ => "invalid JSON response",
            };
        }
        if error.is_decode() || error.is_body() {
            return "could not read the complete response body";
        }
        if error.is_connect() {
            return "could not connect to the server";
        }
        "could not send the request"
    }

    /// A refusal's code, field and request ID in parentheses, or nothing when it gave none.
    fn refusal_detail(
        code: Option<ApiErrorCode>,
        field: Option<&str>,
        request_id: Option<Uuid>,
    ) -> String {
        let parts: Vec<String> = [
            code.map(|code| code.as_str().to_owned()),
            field.map(|field| format!("field {field}")),
            request_id.map(|id| format!("request {id}")),
        ]
        .into_iter()
        .flatten()
        .collect();
        if parts.is_empty() {
            String::new()
        } else {
            format!(" ({})", parts.join(", "))
        }
    }

    /// The status the server answered with, whether or not it gave a reason; `None` when it never answered.
    pub fn status(&self) -> Option<reqwest::StatusCode> {
        match self {
            Self::Rejected(status) | Self::Refused { status, .. } => Some(*status),
            Self::Busy { .. } => Some(reqwest::StatusCode::SERVICE_UNAVAILABLE),
            Self::Configuration(_) | Self::Transport(_) => None,
        }
    }

    /// Whether the server may accept the same request later: it was unreachable or busy, rather than refusing it.
    pub(crate) fn retryable(&self) -> bool {
        match self {
            Self::Transport(_) | Self::Busy { .. } => true,
            Self::Rejected(status) => Self::retryable_status(*status),
            Self::Configuration(_) | Self::Refused { .. } => false,
        }
    }

    /// Whether an HTTP answer says the server, or a proxy in front of it, couldn't take the request now: rate limited, its store unavailable or busy, or no answer from behind a gateway. A plain 500 is a store failure that a retry meets again, so it isn't one.
    pub(crate) const fn retryable_status(status: reqwest::StatusCode) -> bool {
        matches!(
            status,
            reqwest::StatusCode::TOO_MANY_REQUESTS
                | reqwest::StatusCode::BAD_GATEWAY
                | reqwest::StatusCode::SERVICE_UNAVAILABLE
                | reqwest::StatusCode::GATEWAY_TIMEOUT
        )
    }
}

#[derive(Debug)]
pub struct ApiError {
    pub(crate) status: StatusCode,
    pub(crate) message: String,
    pub(crate) decision_id: Option<Uuid>,
    /// A more specific refusal code than its status gives.
    pub(crate) code: Option<ApiErrorCode>,
    /// The request body field it refuses, boxed to keep every handler's error small.
    pub(crate) field: Option<Box<str>>,
    /// The control database failure behind it, which the response names and the server's health records.
    pub(crate) cause: Option<ControlCause>,
}

impl From<ControlError> for ApiError {
    fn from(error: ControlError) -> Self {
        Self::from(&error)
    }
}

/// A failure shared by every request that waited on one read.
impl From<Arc<ControlError>> for ApiError {
    fn from(error: Arc<ControlError>) -> Self {
        Self::from(&*error)
    }
}

/// A write PostgreSQL stopped at its statement limit was rolled back whole, so it asks the caller to retry, as a busy store does; a read that ran past the limit answers 504.
impl From<&ControlError> for ApiError {
    fn from(error: &ControlError) -> Self {
        let cause: Option<ControlCause> = control_cause(error, (&ControlTarget::default(), false))
            .filter(ControlCause::unavailable);
        if let Some(cause) = cause {
            return Self {
                status: StatusCode::SERVICE_UNAVAILABLE,
                message: cause.message.clone(),
                decision_id: None,
                code: None,
                field: None,
                cause: Some(cause),
            };
        }
        if error.transient() || (matches!(error, ControlError::Database(_)) && error.timed_out()) {
            return Self {
                status: StatusCode::SERVICE_UNAVAILABLE,
                message: "control store is busy; retry the request".into(),
                decision_id: None,
                code: None,
                field: None,
                cause: None,
            };
        }
        let plain = |status: StatusCode, message: String, decision_id: Option<Uuid>| Self {
            status,
            message,
            decision_id,
            code: None,
            field: None,
            cause: None,
        };
        match error {
            ControlError::Invalid(message) => plain(StatusCode::BAD_REQUEST, message.clone(), None),
            ControlError::ReadTimedOut(_) => plain(
                StatusCode::GATEWAY_TIMEOUT,
                format!(
                    "This read ran past the control database's {}-minute limit and was stopped",
                    STATEMENT_TIMEOUT.as_secs() / 60
                ),
                None,
            ),
            ControlError::NotCheckingIn(message) => Self {
                code: Some(ApiErrorCode::NotCheckingIn),
                ..plain(StatusCode::CONFLICT, message.clone(), None)
            },
            ControlError::UnregisteredInstance(message) => Self {
                code: Some(ApiErrorCode::UnregisteredInstance),
                ..plain(StatusCode::BAD_REQUEST, message.clone(), None)
            },
            ControlError::Denied {
                reason,
                decision_id,
            } => plain(
                StatusCode::FORBIDDEN,
                format!("{reason}; decision {decision_id}"),
                Some(*decision_id),
            ),
            ControlError::UnreadableSnapshot { .. } => Self {
                code: Some(ApiErrorCode::UnreadableSnapshot),
                ..plain(StatusCode::CONFLICT, error.to_string(), None)
            },
            ControlError::StaleGeneration | ControlError::Fenced(_) => {
                plain(StatusCode::CONFLICT, error.to_string(), None)
            }
            _ => plain(
                StatusCode::INTERNAL_SERVER_ERROR,
                "control-store operation failed".to_owned(),
                None,
            ),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let body = ApiErrorBody {
            error: self.message,
            code: self.code.or(ApiErrorCode::for_status(self.status)),
            field: self.field.map(String::from),
            run_id: None,
            decision_id: self.decision_id,
            request_id: None,
            cause: None,
        };
        let mut response = (self.status, Json(body.clone())).into_response();
        response.extensions_mut().insert(ErrorReply {
            body,
            cause: self.cause,
        });
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        if self.status == StatusCode::UNAUTHORIZED {
            response
                .headers_mut()
                .insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
        }
        response
    }
}
