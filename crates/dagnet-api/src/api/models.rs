//! The API's error bodies, JSON request bodies and outbound client.

use serde::{Deserialize, Serialize};

use crate::api::_helpers::{administrators, person_preferences, service_accounts};
use crate::api::constants::CSRF_HEADER;
use dagnet_auth::access::models::BuiltinRole;

/// Shared administration operations and errors, without host-specific routes.
#[derive(Debug, utoipa::OpenApi)]
#[openapi(
    paths(
        administrators::change,
        administrators::assign,
        administrators::people,
        administrators::holdings,
        service_accounts::list,
        service_accounts::create,
        service_accounts::rotate,
        service_accounts::revoke,
        service_accounts::disable,
        service_accounts::role,
        person_preferences::set,
    ),
    components(schemas(ApiErrorBody, ApiErrorCode, ErrorCause))
)]
pub struct ControlContract;

impl ControlContract {
    /// Name the session header checked by the host's authentication middleware.
    pub fn with_csrf_header(header: &str) -> utoipa::openapi::OpenApi {
        use utoipa::OpenApi;

        let mut document = Self::openapi();
        for path in document.paths.paths.values_mut() {
            for operation in path.post.iter_mut().chain(&mut path.put) {
                for parameter in operation.parameters.iter_mut().flatten() {
                    if parameter.name == CSRF_HEADER {
                        parameter.name = header.to_owned();
                    }
                }
            }
        }
        document
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ApiErrorBody {
    pub error: String,
    /// Why a 4xx other than 401, 403 or 404 refused the request, from a closed set; absent on other errors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<ApiErrorCode>,
    /// The request body field the refusal names, as a dotted path such as `change.reason_code`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    /// The run the refused request addressed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<uuid::Uuid>,
    /// Existing durable denial audit ID; absent when no decision was recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision_id: Option<uuid::Uuid>,
    /// This request's ID, as the server log and the `x-request-id` header name it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_id: Option<uuid::Uuid>,
    /// The control database failure behind the error, when one is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<ErrorCause>,
}

/// Why the server refused a request with a 4xx status other than 401, 403 or 404, whose status already says why and whose body stays minimal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ApiErrorCode {
    /// The request breaks one of the server's rules; the message says which.
    InvalidRequest,
    /// The body isn't JSON the server can parse.
    MalformedBody,
    /// The body is JSON, but `field` is missing, unknown or of the wrong type.
    WrongShape,
    BodyTooLarge,
    UnsupportedMediaType,
    Conflict,
    /// The location the request needs hasn't checked in.
    NotCheckingIn,
    /// The location process hasn't checked in for this target yet; it may retry after its next check-in.
    UnregisteredInstance,
    /// A pinned snapshot the request reads no longer decodes.
    UnreadableSnapshot,
    RateLimited,
    /// The location or worker runs a different release than the server.
    ReleaseMismatch,
    /// A code from a newer server than this client.
    #[serde(other)]
    Other,
}

impl ApiErrorCode {
    /// The code a refusal with `status` has when nothing more specific set one; `None` outside 4xx and for 401, 403 and 404.
    pub const fn for_status(status: axum::http::StatusCode) -> Option<Self> {
        Some(match status {
            axum::http::StatusCode::BAD_REQUEST => Self::InvalidRequest,
            axum::http::StatusCode::CONFLICT => Self::Conflict,
            axum::http::StatusCode::PAYLOAD_TOO_LARGE => Self::BodyTooLarge,
            axum::http::StatusCode::UNSUPPORTED_MEDIA_TYPE => Self::UnsupportedMediaType,
            axum::http::StatusCode::UNPROCESSABLE_ENTITY => Self::WrongShape,
            axum::http::StatusCode::TOO_MANY_REQUESTS => Self::RateLimited,
            _ => return None,
        })
    }

    /// The code as the response body spells it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidRequest => "invalid_request",
            Self::MalformedBody => "malformed_body",
            Self::WrongShape => "wrong_shape",
            Self::BodyTooLarge => "body_too_large",
            Self::UnsupportedMediaType => "unsupported_media_type",
            Self::Conflict => "conflict",
            Self::NotCheckingIn => "not_checking_in",
            Self::UnregisteredInstance => "unregistered_instance",
            Self::UnreadableSnapshot => "unreadable_snapshot",
            Self::RateLimited => "rate_limited",
            Self::ReleaseMismatch => "release_mismatch",
            Self::Other => "other",
        }
    }
}

/// A control database failure as an error response names it: its case and since when it has been failing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ErrorCause {
    pub case: dagnet_store::causes::models::ControlCauseCase,
    pub since: chrono::DateTime<chrono::Utc>,
}

/// A JSON request body whose refusal is an API error naming its code and the field it failed at, unlike axum's plain-text `Json` rejection.
#[derive(Debug)]
pub struct JsonBody<T>(pub T);

/// An error response's body and cause, which the request middleware completes with the request's ID and the cause's place.
#[derive(Clone, Debug)]
pub struct ErrorReply {
    pub body: ApiErrorBody,
    pub cause: Option<dagnet_store::causes::models::ControlCause>,
}

#[derive(Clone, Debug)]
pub struct ControlClient {
    pub client: reqwest::Client,
    pub authorization: reqwest::header::HeaderValue,
    pub base_url: reqwest::Url,
    pub release: ClientRelease,
}

/// The header a client names its release in, as a lowercase header name, and that release when the process knows it; a server refuses machine requests from another release.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClientRelease {
    pub header: &'static str,
    pub version: Option<&'static str>,
}

/// A decompressing reader that fails once it would yield more than `remaining` bytes.
#[derive(Debug)]
pub struct BoundedReader<R> {
    pub inner: R,
    pub remaining: usize,
    pub exceeded: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct MutationResponse {
    pub applied: bool,
}

#[derive(Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct AuthenticationDenial {
    pub error: String,
    pub request_id: uuid::Uuid,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ServiceAccountState {
    pub disabled: bool,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ServiceAccountRole {
    pub role: BuiltinRole,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ServiceKeyPrefix(pub(crate) &'static str);
