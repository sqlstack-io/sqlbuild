//! A location credential publishes and reads only its own location's snapshots.

use dagnet_server::api::main::machine::admit_snapshot::admit_snapshot;
use dagnet_server::api::main::machine::require_location::require_location;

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
use crate::snapshots::models::{CurrentSnapshot, SnapshotInput};
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::TokenIdentity;
use dagnet_server::api::models::DevelopmentScope;
use dagnet_server::snapshots::main::current_snapshot_record::current_snapshot_record;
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
    let (input, pause_new) = admit_snapshot(
        &identity,
        (
            location_id,
            &target,
            development.as_ref().map(|scope| &scope.0),
        ),
        (headers, body),
        (
            crate::api::constants::MACHINE_RELEASE,
            |input: &SnapshotInput| (input.location_id, &input.target, &input.sqb_version),
        ),
    )
    .await?;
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

use dagnet_server::platform::models::SnapshotRecord;

/// Only the two clock-dependent documents are needed to recognize an unchanged restart.
pub(crate) async fn calendar_publication(
    State(store): State<ControlStore>,
    Extension(identity): Extension<TokenIdentity>,
    Path((location, target)): Path<(Uuid, String)>,
) -> Result<Json<Option<crate::snapshots::types::CalendarPublication>>, ApiError> {
    use dagnet_server::snapshots::main::{
        read_current_record::read_current_record, read_snapshot_documents::read_snapshot_documents,
    };
    use dagnet_store::store::{
        main::{begin::begin, commit::commit},
        models::TransactionMode,
    };
    require_location(&identity, location)?;
    let (tx, record) = read_current_record(
        begin(&store, TransactionMode::Read).await?,
        (location, &target),
    )
    .await?;
    let Some(record) = record else {
        commit(tx).await?;
        return Ok(Json(None));
    };
    let (tx, docs) = read_snapshot_documents(
        tx,
        record.snapshot_id,
        Some(&["calendar_renewals", "triggers"]),
    )
    .await?;
    commit(tx).await?;
    Ok(Json(Some((record, docs))))
}

pub(crate) async fn calendar_poll(
    State(store): State<ControlStore>,
    Extension(identity): Extension<TokenIdentity>,
    Path((location, target)): Path<(Uuid, String)>,
    Json(session): Json<Uuid>,
) -> Result<Json<Option<dagnet_server::calendars::models::CalendarRequest>>, ApiError> {
    require_location(&identity, location)?;
    Ok(Json(
        dagnet_server::calendars::main::poll_calendar_request::poll_calendar_request(
            &store,
            (location, &target),
            session,
        )
        .await?,
    ))
}

pub(crate) async fn calendar_complete(
    State(store): State<ControlStore>,
    Extension(identity): Extension<TokenIdentity>,
    Path((location, target)): Path<(Uuid, String)>,
    Json(reply): Json<dagnet_server::calendars::models::CalendarReply>,
) -> Result<Json<String>, ApiError> {
    require_location(&identity, location)?;
    Ok(Json(
        dagnet_server::calendars::main::complete_calendar::complete_calendar(
            &store,
            (location, &target),
            reply,
        )
        .await?,
    ))
}
