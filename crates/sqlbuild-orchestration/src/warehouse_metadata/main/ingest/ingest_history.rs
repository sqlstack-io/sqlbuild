//! A location's page of warehouse history goes to the mirror of its kind.

use uuid::Uuid;

use crate::store::errors::ControlError;
use crate::store::models::ControlStore;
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
use crate::warehouse_metadata::models::{
    MetadataBatch, WarehouseHistoryKind, WarehouseSyncResponse,
};

/// Mirror `batch` as its kind's history.
pub async fn ingest_history(
    store: &ControlStore,
    scope: (Uuid, &str),
    batch: &MetadataBatch,
) -> Result<WarehouseSyncResponse, ControlError> {
    match batch.kind {
        WarehouseHistoryKind::Fingerprints => ingest_fingerprints(store, scope, batch).await,
        WarehouseHistoryKind::SourceFreshness => ingest_source_freshness(store, scope, batch).await,
        WarehouseHistoryKind::AuditResults => ingest_audit_results(store, scope, batch).await,
        WarehouseHistoryKind::JanitorEvents => ingest_janitor_events(store, scope, batch).await,
        WarehouseHistoryKind::Migrations => ingest_migrations(store, scope, batch).await,
        WarehouseHistoryKind::OldNameViews => ingest_old_name_views(store, scope, batch).await,
        WarehouseHistoryKind::Microbatches => ingest_microbatches(store, scope, batch).await,
        WarehouseHistoryKind::ColumnMigrations => {
            ingest_column_migrations(store, scope, batch).await
        }
        WarehouseHistoryKind::NodeResults => ingest_node_results(store, scope, batch).await,
        WarehouseHistoryKind::Consumption => ingest_consumption(store, scope, batch).await,
        WarehouseHistoryKind::Observations => ingest_observations(store, scope, batch).await,
        WarehouseHistoryKind::ResourceCosts => ingest_resource_costs(store, scope, batch).await,
        WarehouseHistoryKind::Catalog => ingest_catalog(store, scope, batch).await,
        WarehouseHistoryKind::Statistics => ingest_statistics(store, scope, batch).await,
    }
}
