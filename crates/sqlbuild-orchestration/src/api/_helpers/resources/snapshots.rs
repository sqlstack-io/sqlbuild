//! A location credential publishes and reads only its own location's snapshots.

use dagnet_server::api::main::machine::admit_snapshot::admit_snapshot;
use dagnet_server::api::main::machine::require_location::require_location;

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::{Extension, Json};
use uuid::Uuid;

use crate::api::_helpers::resources::docker_image;
use crate::api::models::{DockerImageSource, PublicationScope};
use crate::snapshots::main::publication::publish_development_snapshot::publish_development_snapshot;
use crate::snapshots::main::publication::publish_snapshot::publish_snapshot;
use crate::snapshots::main::reads::current_snapshot::current_snapshot;
use crate::snapshots::models::{CurrentSnapshot, SnapshotInput};
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::TokenIdentity;
use dagnet_server::api::models::DevelopmentScope;
use dagnet_server::snapshots::main::current_snapshot_record::current_snapshot_record;
use dagnet_store::store::models::ControlStore;

pub(crate) fn checkout_routes(
    store: &ControlStore,
    targets: dagnet_server::api::types::PublicationTargets,
) -> axum::Router<ControlStore> {
    use axum::routing::post;
    dagnet_server::api::main::transport::host_publication_routes::host_publication_routes(
        store,
        (
            crate::api::constants::MACHINE_RELEASE,
            crate::authorization::constants::SERVICE_KEY_PREFIX,
        ),
        targets,
        axum::Router::new()
            .route("/active", axum::routing::get(active_checkout))
            .route("/default/requests/{publication_id}/compiled", post(publish))
            .route(
                "/default/requests/{publication_id}/error",
                post(compile_error),
            ),
    )
}

async fn active_checkout(
    State(store): State<ControlStore>,
    Extension(identity): Extension<TokenIdentity>,
    Path((location_id, target)): Path<(Uuid, String)>,
) -> Result<
    Json<
        Option<(
            SnapshotRecord,
            Option<dagnet_store::snapshots::models::Source>,
            Vec<crate::warehouse_metadata::models::WarehouseStateLocation>,
        )>,
    >,
    ApiError,
> {
    require_location(&identity, location_id)?;
    let Some(record) = current_snapshot_record(&store, location_id, &target).await? else {
        return Ok(Json(None));
    };
    let source = dagnet_store::snapshots::main::default_source::default_source(
        &store,
        (location_id, &target, record.snapshot_id),
    )
    .await?;
    let locations = if source.is_none() {
        let nodes = crate::snapshots::main::reads::snapshot_nodes::snapshot_nodes(
            &store,
            record.snapshot_id,
        )
        .await?;
        crate::snapshots::main::reads::state_destinations::state_destinations(&nodes)
            .into_iter()
            .collect()
    } else {
        Vec::new()
    };
    Ok(Json(Some((record, source, locations))))
}

async fn compile_error(
    State(store): State<ControlStore>,
    (Extension(identity), Extension(targets)): (
        Extension<TokenIdentity>,
        Extension<dagnet_server::api::types::PublicationTargets>,
    ),
    Path((location_id, target, id)): Path<(Uuid, String, Uuid)>,
    Json(message): Json<String>,
) -> Result<Json<()>, ApiError> {
    require_location(&identity, location_id)?;
    if !targets.contains_key(&target) {
        return Err(dagnet_store::store::errors::ControlError::Fenced(None).into());
    }
    let scope = dagnet_store::snapshots::models::Target {
        location_id,
        target,
        allow_named_snapshots: false,
    };
    dagnet_store::store::main::write::write(&store, |tx| {
        dagnet_store::snapshots::main::record_publication::record_publication(
            tx,
            (&scope, dagnet_store::snapshots::constants::DEFAULT, id),
            Err(&message),
        )
    })
    .await?;
    Ok(Json(()))
}

#[utoipa::path(post, path = "/api/locations/{location_id}/targets/{target}/snapshots",
    params(("location_id" = Uuid, Path), ("target" = String, Path)),
    request_body = SnapshotInput,
    responses((status = 200, body = SnapshotRecord), (status = 400, body = dagnet_api::api::models::ApiErrorBody),
        (status = 401, description = "Invalid credential"), (status = 403, description = "Location not authorized"),
        (status = 409, description = "Stale generation, or a snapshot from another SQLBuild release"), (status = 413, description = "Body over its wire or decompressed bound"),
        (status = 415, description = "Content encoding other than gzip")), security(("bearer" = [])))]
pub(crate) async fn publish(
    State(store): State<ControlStore>,
    (Extension(identity), Extension(images), Extension(targets)): (
        Extension<TokenIdentity>,
        Extension<std::sync::Arc<Vec<DockerImageSource>>>,
        Extension<dagnet_server::api::types::PublicationTargets>,
    ),
    (
        Path(PublicationScope {
            location_id,
            target,
            publication_id,
        }),
        development,
        headers,
    ): (
        Path<PublicationScope>,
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
    if targets.contains_key(&target) != publication_id.is_some() {
        if publication_id.is_some() {
            return Err(
                dagnet_server::api::main::transport::missing_store::missing_store(&target).into(),
            );
        }
        return Err(dagnet_store::store::errors::ControlError::Invalid(format!(
            "Target {target} has artifact_store configured. Use `sqb publish` instead of `sqb location publish`."
        )).into());
    }
    let input = docker_image::pin(&images, input).await?;
    Ok(Json(if let Some(id) = publication_id {
        crate::snapshots::main::publication::publish_snapshot_with_defaults::publish_snapshot_with_defaults(
            &store,
            &input,
            pause_new,
            Some(id),
        )
        .await?
    } else if pause_new {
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

/// Return the calendar documents and discovery clocks needed to recognize an unchanged restart.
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
    use crate::discovered_sets::constants::{DISCOVERED_DOCUMENT, DISCOVERY_CLOCKS};
    let (tx, mut docs) = read_snapshot_documents(
        tx,
        record.snapshot_id,
        Some(&["calendar_renewals", "triggers", DISCOVERED_DOCUMENT]),
    )
    .await?;
    commit(tx).await?;
    if let Some(sets) = docs
        .get_mut(DISCOVERED_DOCUMENT)
        .and_then(serde_json::Value::as_object_mut)
    {
        for set in sets
            .values_mut()
            .filter_map(serde_json::Value::as_object_mut)
        {
            set.retain(|key, _| DISCOVERY_CLOCKS.contains(&key.as_str()));
        }
    }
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
