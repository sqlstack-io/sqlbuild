//! An authenticated location can mirror only its own registered reader's target.

use dagnet_server::api::main::machine::require_location::require_location;

use axum::extract::{Path, State};
use axum::{Extension, Json};
use uuid::Uuid;

use crate::api::models::ServerFacts;
use crate::warehouse_metadata::main::ingest::ingest_audit_results::ingest_audit_results;
use crate::warehouse_metadata::main::ingest::ingest_catalog::ingest_catalog;
use crate::warehouse_metadata::main::ingest::ingest_column_migrations::ingest_column_migrations;
use crate::warehouse_metadata::main::ingest::ingest_consumption::ingest_consumption;
use crate::warehouse_metadata::main::ingest::ingest_fingerprints::ingest_fingerprints;
use crate::warehouse_metadata::main::ingest::ingest_janitor_events::ingest_janitor_events;
use crate::warehouse_metadata::main::ingest::ingest_microbatches::ingest_microbatches;
use crate::warehouse_metadata::main::ingest::ingest_migrations::ingest_migrations;
use crate::warehouse_metadata::main::ingest::ingest_node_results::ingest_node_results;
use crate::warehouse_metadata::main::ingest::ingest_observations::ingest_observations;
use crate::warehouse_metadata::main::ingest::ingest_old_name_views::ingest_old_name_views;
use crate::warehouse_metadata::main::ingest::ingest_resource_costs::ingest_resource_costs;
use crate::warehouse_metadata::main::ingest::ingest_source_freshness::ingest_source_freshness;
use crate::warehouse_metadata::main::ingest::ingest_statistics::ingest_statistics;
use crate::warehouse_metadata::main::location_reads::read_compatibility_views::read_compatibility_views;
use crate::warehouse_metadata::main::location_reads::read_preview_copy::read_preview_copy;
use crate::warehouse_metadata::main::location_reads::read_statistics_due::read_statistics_due;
use crate::warehouse_metadata::main::location_reads::read_sync_due::read_sync_due;
use crate::warehouse_metadata::main::location_reads::read_watermark::read_watermark;
use crate::warehouse_metadata::main::reconcile::read_record_hashes::read_record_hashes;
use crate::warehouse_metadata::main::reconcile::read_scan_tokens::read_scan_tokens;
use crate::warehouse_metadata::main::reconcile::remove_records::remove_records;
use crate::warehouse_metadata::main::reconcile::save_scan_token::save_scan_token;
use crate::warehouse_metadata::models::{
    CompatibilityViews, CompatibilityViewsRead, MetadataBatch, PreviewCopy, PreviewCopyRead,
    StatisticsDueRead, StatisticsRead, WarehouseHistoryKind, WarehouseRecordHashRead,
    WarehouseRecordHashes, WarehouseRecordRemoval, WarehouseScanTokenRead, WarehouseScanTokenSave,
    WarehouseScanTokens, WarehouseSyncDue, WarehouseSyncDueRead, WarehouseSyncResponse,
    WarehouseWatermarkRead,
};
use dagnet_api::api::errors::ApiError;
use dagnet_auth::credentials::models::TokenIdentity;
use dagnet_store::store::models::ControlStore;

#[utoipa::path(post, path = "/api/locations/{location_id}/targets/{target}/metadata", operation_id = "report_metadata",
    params(("location_id" = Uuid, Path), ("target" = String, Path)), request_body = MetadataBatch,
    responses((status = 200, body = WarehouseSyncResponse), (status = 400, body = dagnet_api::api::models::ApiErrorBody),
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
    let response = match batch.kind {
        WarehouseHistoryKind::Fingerprints => ingest_fingerprints(&store, scope, &batch).await,
        WarehouseHistoryKind::SourceFreshness => {
            ingest_source_freshness(&store, scope, &batch).await
        }
        WarehouseHistoryKind::AuditResults => ingest_audit_results(&store, scope, &batch).await,
        WarehouseHistoryKind::JanitorEvents => ingest_janitor_events(&store, scope, &batch).await,
        WarehouseHistoryKind::Migrations => ingest_migrations(&store, scope, &batch).await,
        WarehouseHistoryKind::OldNameViews => ingest_old_name_views(&store, scope, &batch).await,
        WarehouseHistoryKind::Microbatches => ingest_microbatches(&store, scope, &batch).await,
        WarehouseHistoryKind::ColumnMigrations => {
            ingest_column_migrations(&store, scope, &batch).await
        }
        WarehouseHistoryKind::NodeResults => ingest_node_results(&store, scope, &batch).await,
        WarehouseHistoryKind::Consumption => ingest_consumption(&store, scope, &batch).await,
        WarehouseHistoryKind::Observations => ingest_observations(&store, scope, &batch).await,
        WarehouseHistoryKind::ResourceCosts => ingest_resource_costs(&store, scope, &batch).await,
        WarehouseHistoryKind::Catalog => ingest_catalog(&store, scope, &batch).await,
        WarehouseHistoryKind::Statistics => ingest_statistics(&store, scope, &batch).await,
    }?;
    Ok(Json(response))
}

#[utoipa::path(post, path = "/api/locations/{location_id}/targets/{target}/metadata/statistics-due",
    params(("location_id" = Uuid, Path), ("target" = String, Path)), request_body = StatisticsDueRead,
    responses((status = 200, body = StatisticsRead), (status = 400, body = dagnet_api::api::models::ApiErrorBody),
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

#[utoipa::path(post, path = "/api/locations/{location_id}/targets/{target}/metadata/compatibility-views",
    params(("location_id" = Uuid, Path), ("target" = String, Path)), request_body = CompatibilityViewsRead,
    responses((status = 200, body = CompatibilityViews), (status = 400, body = dagnet_api::api::models::ApiErrorBody),
        (status = 401, description = "Invalid credential"), (status = 403, description = "Location not authorized"),
        (status = 409, description = "Reader generation fenced")), security(("bearer" = [])))]
pub(crate) async fn compatibility_views(
    State(store): State<ControlStore>,
    Extension(identity): Extension<TokenIdentity>,
    Path((location_id, target)): Path<(Uuid, String)>,
    Json(request): Json<CompatibilityViewsRead>,
) -> Result<Json<CompatibilityViews>, ApiError> {
    require_location(&identity, location_id)?;
    Ok(Json(
        read_compatibility_views(&store, (location_id, &target), &request).await?,
    ))
}

#[utoipa::path(post, path = "/api/locations/{location_id}/targets/{target}/metadata/watermark",
    params(("location_id" = Uuid, Path), ("target" = String, Path)), request_body = WarehouseWatermarkRead,
    responses((status = 200, body = Option<chrono::DateTime<chrono::Utc>>),
        (status = 400, body = dagnet_api::api::models::ApiErrorBody),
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
    responses((status = 200, body = WarehouseSyncDue), (status = 400, body = dagnet_api::api::models::ApiErrorBody),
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
    responses((status = 200, body = PreviewCopy), (status = 400, body = dagnet_api::api::models::ApiErrorBody),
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
    responses((status = 200, body = WarehouseRecordHashes), (status = 400, body = dagnet_api::api::models::ApiErrorBody),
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
    responses((status = 200, body = WarehouseSyncResponse), (status = 400, body = dagnet_api::api::models::ApiErrorBody),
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
    responses((status = 200, body = WarehouseScanTokens), (status = 400, body = dagnet_api::api::models::ApiErrorBody),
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
    responses((status = 200, body = WarehouseSyncResponse), (status = 400, body = dagnet_api::api::models::ApiErrorBody),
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
