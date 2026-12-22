use crate::api::_helpers::machine::release::same_snapshot_release;
use crate::api::main::machine::require_location::require_location;
use crate::api::models::{DevelopmentScope, MachineRelease};
use crate::api::types::SnapshotMetadata;
use axum::body::Bytes;
use axum::http::{HeaderMap, StatusCode};
use dagnet_api::api::constants::DECOMPRESSED_BODY_BYTES;
use dagnet_api::api::errors::ApiError;
use dagnet_api::api::main::request_json::request_json;
use dagnet_auth::credentials::models::TokenIdentity;
use uuid::Uuid;

/// Authenticate before decoding. Return whether new triggers must start paused.
pub async fn admit_snapshot<T: serde::de::DeserializeOwned + Send + 'static>(
    identity: &TokenIdentity,
    (location_id, target, development): (Uuid, &str, Option<&DevelopmentScope>),
    (headers, body): (HeaderMap, Bytes),
    (host, metadata): (MachineRelease, SnapshotMetadata<T>),
) -> Result<(T, bool), ApiError> {
    require_location(identity, location_id)?;
    let input: T =
        tokio::task::spawn_blocking(move || request_json(&headers, &body, DECOMPRESSED_BODY_BYTES))
            .await
            .map_err(|_| ApiError {
                status: StatusCode::INTERNAL_SERVER_ERROR,
                message: "snapshot decoding stopped".into(),
                decision_id: None,
                code: None,
                field: None,
                cause: None,
            })??;
    let (published_location, published_target, version) = metadata(&input);
    if published_location != location_id || published_target != target {
        return Err(ApiError {
            status: StatusCode::BAD_REQUEST,
            message: "snapshot does not match the requested location and target".into(),
            decision_id: None,
            code: None,
            field: None,
            cause: None,
        });
    }
    if development.is_none() {
        same_snapshot_release(host, version)?;
    }
    let pause_new = if let Some(scope) = development {
        if scope.location_id != location_id || scope.target != target {
            return Err(ApiError {
                status: StatusCode::FORBIDDEN,
                message: "snapshot is outside the development scope".into(),
                decision_id: None,
                code: None,
                field: None,
                cause: None,
            });
        }
        !scope.triggers
    } else {
        false
    };
    Ok((input, pause_new))
}
