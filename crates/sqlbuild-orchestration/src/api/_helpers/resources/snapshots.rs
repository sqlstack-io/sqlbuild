//! A location credential publishes and reads only its own location's snapshots.

use dagnet_server::api::main::machine::require_location::require_location;
use dagnet_server::api::main::machine::same_snapshot_release::same_snapshot_release;

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::{Extension, Json};
use uuid::Uuid;

use crate::api::_helpers::resources::docker_image;
use crate::api::models::DockerImageSource;
use crate::snapshots::main::publication::publish_development_snapshot::publish_development_snapshot;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::snapshots::main::reads::current_snapshot::current_snapshot;
use crate::snapshots::main::reads::current_snapshot_record::current_snapshot_record;
use crate::snapshots::models::{CurrentSnapshot, SnapshotInput, SnapshotRecord};
use dagnet_api::api::constants::DECOMPRESSED_BODY_BYTES;
use dagnet_api::api::errors::ApiError;
use dagnet_api::api::main::request_json::request_json;
use dagnet_auth::credentials::models::TokenIdentity;
use dagnet_server::api::models::DevelopmentScope;
use dagnet_store::store::models::ControlStore;

#[utoipa::path(post, path = "/api/locations/{location_id}/targets/{target}/snapshots",
    params(("location_id" = Uuid, Path), ("target" = String, Path)),
    request_body = SnapshotInput,
    responses((status = 200, body = SnapshotRecord), (status = 400, body = dagnet_api::api::models::ApiErrorBody),
        (status = 401, description = "Invalid credential"), (status = 403, description = "Location not authorized"),
        (status = 409, description = "Stale generation, or a snapshot from another SQLBuild release"), (status = 413, description = "Body over its wire or decompressed bound"),
        (status = 415, description = "Content encoding other than gzip")), security(("bearer" = [])))]
pub(crate) async fn publish(
    State(store): State<ControlStore>,
    (Extension(identity), Extension(images)): (
        Extension<TokenIdentity>,
        Extension<std::sync::Arc<Vec<DockerImageSource>>>,
    ),
    (Path((location_id, target)), development, headers): (
        Path<(Uuid, String)>,
        Option<Extension<DevelopmentScope>>,
        HeaderMap,
    ),
    body: Bytes,
) -> Result<Json<SnapshotRecord>, ApiError> {
    require_location(&identity, location_id)?;
    let input: SnapshotInput =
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
    if input.location_id != location_id || input.target != target {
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
        same_snapshot_release(crate::api::constants::MACHINE_RELEASE, &input.sqb_version)?;
    }
    let pause_new = if let Some(Extension(scope)) = development {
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
    let input = docker_image::pin(&images, input).await?;
    Ok(Json(if pause_new {
        publish_development_snapshot(&store, &input).await?
    } else {
        publish_snapshot(&store, &input).await?
    }))
}

#[utoipa::path(get, path = "/api/locations/{location_id}/targets/{target}/snapshots",
    params(("location_id" = Uuid, Path), ("target" = String, Path)),
    responses((status = 200, body = CurrentSnapshot), (status = 401, description = "Invalid credential"),
        (status = 403, description = "Location not authorized"), (status = 404, description = "No successful snapshot")),
    security(("bearer" = [])))]
pub(crate) async fn current(
    State(store): State<ControlStore>,
    Extension(identity): Extension<TokenIdentity>,
    Path((location_id, target)): Path<(Uuid, String)>,
) -> Result<Json<CurrentSnapshot>, ApiError> {
    require_location(&identity, location_id)?;
    let current = current_snapshot(&store, location_id, &target)
        .await?
        .ok_or_else(|| ApiError {
            status: StatusCode::NOT_FOUND,
            message: "no successful snapshot".into(),
            decision_id: None,
            code: None,
            field: None,
            cause: None,
        })?;
    Ok(Json(current))
}

#[utoipa::path(get, path = "/api/locations/{location_id}/targets/{target}/snapshots/metadata",
    params(("location_id" = Uuid, Path), ("target" = String, Path)),
    responses((status = 200, body = SnapshotRecord), (status = 401, description = "Invalid credential"),
        (status = 403, description = "Location not authorized"), (status = 404, description = "No successful snapshot")),
    security(("bearer" = [])))]
pub(crate) async fn metadata(
    State(store): State<ControlStore>,
    Extension(identity): Extension<TokenIdentity>,
    Path((location_id, target)): Path<(Uuid, String)>,
) -> Result<Json<SnapshotRecord>, ApiError> {
    require_location(&identity, location_id)?;
    let record = current_snapshot_record(&store, location_id, &target)
        .await?
        .ok_or_else(|| ApiError {
            status: StatusCode::NOT_FOUND,
            message: "no successful snapshot".into(),
            decision_id: None,
            code: None,
            field: None,
            cause: None,
        })?;
    Ok(Json(record))
}
