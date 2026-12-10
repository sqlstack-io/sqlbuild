//! An authenticated location can mirror only its own registered reader's target.

use axum::extract::{Path, State};
use axum::{Extension, Json};
use uuid::Uuid;

use crate::api::_helpers::authentication::bearer::require_location;
use crate::api::errors::ApiError;
use crate::api::models::ServerFacts;
use crate::credentials::models::TokenIdentity;
use crate::store::models::ControlStore;
use crate::warehouse_metadata::main::ingest::ingest_history::ingest_history;
use crate::warehouse_metadata::main::location_reads::read_preview_copy::read_preview_copy;
use crate::warehouse_metadata::main::location_reads::read_statistics_due::read_statistics_due;
use crate::warehouse_metadata::main::location_reads::read_sync_due::read_sync_due;
use crate::warehouse_metadata::main::location_reads::read_watermark::read_watermark;
use crate::warehouse_metadata::main::reconcile::read_record_hashes::read_record_hashes;
use crate::warehouse_metadata::main::reconcile::read_scan_tokens::read_scan_tokens;
use crate::warehouse_metadata::main::reconcile::remove_records::remove_records;
use crate::warehouse_metadata::main::reconcile::save_scan_token::save_scan_token;
use crate::warehouse_metadata::models::{
    MetadataBatch, PreviewCopy, PreviewCopyRead, StatisticsDueRead, StatisticsRead,
    WarehouseRecordHashRead, WarehouseRecordHashes, WarehouseRecordRemoval, WarehouseScanTokenRead,
    WarehouseScanTokenSave, WarehouseScanTokens, WarehouseSyncDue, WarehouseSyncDueRead,
    WarehouseSyncResponse, WarehouseWatermarkRead,
};

#[utoipa::path(post, path = "/api/locations/{location_id}/targets/{target}/metadata", operation_id = "report_metadata",
    params(("location_id" = Uuid, Path), ("target" = String, Path)), request_body = MetadataBatch,
    responses((status = 200, body = WarehouseSyncResponse), (status = 400, body = crate::api::models::ApiErrorBody),
        (status = 401, description = "Invalid credential"), (status = 403, description = "Location not authorized"),
        (status = 409, description = "Reader generation fenced")), security(("bearer" = [])))]
pub(crate) async fn report(
    State(store): State<ControlStore>,
    Extension(identity): Extension<TokenIdentity>,
    Path((location_id, target)): Path<(Uuid, String)>,
    Json(batch): Json<MetadataBatch>,
) -> Result<Json<WarehouseSyncResponse>, ApiError> {
    require_location(&identity, location_id)?;
    let scope = (location_id, target.as_str());
    let response = ingest_history(&store, scope, &batch).await?;
    Ok(Json(response))
}

#[utoipa::path(post, path = "/api/locations/{location_id}/targets/{target}/metadata/statistics-due",
    params(("location_id" = Uuid, Path), ("target" = String, Path)), request_body = StatisticsDueRead,
    responses((status = 200, body = StatisticsRead), (status = 400, body = crate::api::models::ApiErrorBody),
        (status = 401, description = "Invalid credential"), (status = 403, description = "Location not authorized"),
        (status = 409, description = "Reader generation fenced")), security(("bearer" = [])))]
pub(crate) async fn statistics_due(
    State(store): State<ControlStore>,
    Extension(identity): Extension<TokenIdentity>,
    Path((location_id, target)): Path<(Uuid, String)>,
    Json(request): Json<StatisticsDueRead>,
) -> Result<Json<StatisticsRead>, ApiError> {
    require_location(&identity, location_id)?;
    Ok(Json(
        read_statistics_due(&store, (location_id, &target), &request).await?,
    ))
}

#[utoipa::path(post, path = "/api/locations/{location_id}/targets/{target}/metadata/watermark",
    params(("location_id" = Uuid, Path), ("target" = String, Path)), request_body = WarehouseWatermarkRead,
    responses((status = 200, body = Option<chrono::DateTime<chrono::Utc>>),
        (status = 400, body = crate::api::models::ApiErrorBody),
        (status = 401, description = "Invalid credential"), (status = 403, description = "Location not authorized"),
        (status = 409, description = "Reader generation fenced")),
    security(("bearer" = [])))]
pub(crate) async fn watermark(
    State(store): State<ControlStore>,
    Extension(identity): Extension<TokenIdentity>,
    Path((location_id, target)): Path<(Uuid, String)>,
    Json(request): Json<WarehouseWatermarkRead>,
) -> Result<Json<Option<chrono::DateTime<chrono::Utc>>>, ApiError> {
    require_location(&identity, location_id)?;
    Ok(Json(
        read_watermark(&store, (location_id, &target), &request).await?,
    ))
}

#[utoipa::path(post, path = "/api/locations/{location_id}/targets/{target}/metadata/sync-due",
    params(("location_id" = Uuid, Path), ("target" = String, Path)), request_body = WarehouseSyncDueRead,
    responses((status = 200, body = WarehouseSyncDue), (status = 400, body = crate::api::models::ApiErrorBody),
        (status = 401, description = "Invalid credential"), (status = 403, description = "Location not authorized"),
        (status = 409, description = "Reader generation fenced")),
    security(("bearer" = [])))]
pub(crate) async fn sync_due(
    (State(store), Extension(facts)): (State<ControlStore>, Extension<ServerFacts>),
    Extension(identity): Extension<TokenIdentity>,
    Path((location_id, target)): Path<(Uuid, String)>,
    Json(request): Json<WarehouseSyncDueRead>,
) -> Result<Json<WarehouseSyncDue>, ApiError> {
    require_location(&identity, location_id)?;
    let versions: u16 = facts.state_history.kept_versions(&store);
    Ok(Json(
        read_sync_due(&store, (location_id, &target), (&request, versions)).await?,
    ))
}

#[utoipa::path(post, path = "/api/locations/{location_id}/targets/{target}/metadata/preview-copy",
    params(("location_id" = Uuid, Path), ("target" = String, Path)), request_body = PreviewCopyRead,
    responses((status = 200, body = PreviewCopy), (status = 400, body = crate::api::models::ApiErrorBody),
        (status = 401, description = "Invalid credential"), (status = 403, description = "Location not authorized"),
        (status = 409, description = "Reader generation fenced")),
    security(("bearer" = [])))]
pub(crate) async fn preview_copy(
    State(store): State<ControlStore>,
    Extension(identity): Extension<TokenIdentity>,
    Path((location_id, target)): Path<(Uuid, String)>,
    Json(request): Json<PreviewCopyRead>,
) -> Result<Json<PreviewCopy>, ApiError> {
    require_location(&identity, location_id)?;
    Ok(Json(
        read_preview_copy(&store, (location_id, &target), &request).await?,
    ))
}

#[utoipa::path(post, path = "/api/locations/{location_id}/targets/{target}/metadata/record-hashes",
    params(("location_id" = Uuid, Path), ("target" = String, Path)), request_body = WarehouseRecordHashRead,
    responses((status = 200, body = WarehouseRecordHashes), (status = 400, body = crate::api::models::ApiErrorBody),
        (status = 401, description = "Invalid credential"), (status = 403, description = "Location not authorized"),
        (status = 409, description = "Reader generation fenced")), security(("bearer" = [])))]
pub(crate) async fn record_hashes(
    State(store): State<ControlStore>,
    Extension(identity): Extension<TokenIdentity>,
    Path((location_id, target)): Path<(Uuid, String)>,
    Json(request): Json<WarehouseRecordHashRead>,
) -> Result<Json<WarehouseRecordHashes>, ApiError> {
    require_location(&identity, location_id)?;
    Ok(Json(
        read_record_hashes(&store, (location_id, &target), &request).await?,
    ))
}

#[utoipa::path(post, path = "/api/locations/{location_id}/targets/{target}/metadata/record-removal",
    params(("location_id" = Uuid, Path), ("target" = String, Path)), request_body = WarehouseRecordRemoval,
    responses((status = 200, body = WarehouseSyncResponse), (status = 400, body = crate::api::models::ApiErrorBody),
        (status = 401, description = "Invalid credential"), (status = 403, description = "Location not authorized"),
        (status = 409, description = "Reader generation fenced")), security(("bearer" = [])))]
pub(crate) async fn record_removal(
    State(store): State<ControlStore>,
    Extension(identity): Extension<TokenIdentity>,
    Path((location_id, target)): Path<(Uuid, String)>,
    Json(request): Json<WarehouseRecordRemoval>,
) -> Result<Json<WarehouseSyncResponse>, ApiError> {
    require_location(&identity, location_id)?;
    Ok(Json(
        remove_records(&store, (location_id, &target), &request).await?,
    ))
}

#[utoipa::path(post, path = "/api/locations/{location_id}/targets/{target}/metadata/scan-tokens",
    params(("location_id" = Uuid, Path), ("target" = String, Path)), request_body = WarehouseScanTokenRead,
    responses((status = 200, body = WarehouseScanTokens), (status = 400, body = crate::api::models::ApiErrorBody),
        (status = 401, description = "Invalid credential"), (status = 403, description = "Location not authorized"),
        (status = 409, description = "Reader generation fenced")), security(("bearer" = [])))]
pub(crate) async fn scan_tokens(
    State(store): State<ControlStore>,
    Extension(identity): Extension<TokenIdentity>,
    Path((location_id, target)): Path<(Uuid, String)>,
    Json(request): Json<WarehouseScanTokenRead>,
) -> Result<Json<WarehouseScanTokens>, ApiError> {
    require_location(&identity, location_id)?;
    Ok(Json(
        read_scan_tokens(&store, (location_id, &target), &request).await?,
    ))
}

#[utoipa::path(post, path = "/api/locations/{location_id}/targets/{target}/metadata/scan-token",
    params(("location_id" = Uuid, Path), ("target" = String, Path)), request_body = WarehouseScanTokenSave,
    responses((status = 200, body = WarehouseSyncResponse), (status = 400, body = crate::api::models::ApiErrorBody),
        (status = 401, description = "Invalid credential"), (status = 403, description = "Location not authorized"),
        (status = 409, description = "Reader generation fenced")), security(("bearer" = [])))]
pub(crate) async fn scan_token(
    State(store): State<ControlStore>,
    Extension(identity): Extension<TokenIdentity>,
    Path((location_id, target)): Path<(Uuid, String)>,
    Json(request): Json<WarehouseScanTokenSave>,
) -> Result<Json<WarehouseSyncResponse>, ApiError> {
    require_location(&identity, location_id)?;
    Ok(Json(
        save_scan_token(&store, (location_id, &target), &request).await?,
    ))
}
