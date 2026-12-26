//! A location plans from the warehouse state its synced copy describes.

use sqlbuild_state::warehouse_state::models::{
    StateConsumption, StateFingerprint, StateLatestRun, StateMigration, StateObservation,
    StateOldNameView, SyncedProvenance, WarehouseStateParts,
};

use crate::warehouse_metadata::_helpers::mirror_pages::{location, relation};
use crate::warehouse_metadata::models::{
    PreviewCopy, WarehouseMigrationRecord, WarehouseOldNameRecord,
};

/// One mirrored model move as the state holds it.
fn state_migration(record: WarehouseMigrationRecord) -> StateMigration {
    StateMigration {
        location: location(record.state_database, record.state_schema),
        event_id: record.event_id,
        target_name: record.target_name,
        origin_model: record.origin_model,
        origin_database: record.origin_database,
        origin_schema: record.origin_schema,
        origin_name: record.origin_name,
        destination_model: record.destination_model,
        destination_database: record.destination_database,
        destination_schema: record.destination_schema,
        destination_name: record.destination_name,
        origin_version_hash: record.origin_version_hash,
        discovery: record.discovery,
        decision: record.decision,
        run_id: record.run_id,
        created_at: record.created_at,
    }
}

/// One mirrored old-name view step as the state holds it.
fn state_old_name_view(record: WarehouseOldNameRecord) -> StateOldNameView {
    StateOldNameView {
        location: location(record.state_database, record.state_schema),
        event_id: record.event_id,
        target_name: record.target_name,
        event_type: record.event_type,
        migration_event_id: record.migration_event_id,
        destination_model: record.destination_model,
        old_database: record.old_database,
        old_schema: record.old_schema,
        old_name: record.old_name,
        new_database: record.new_database,
        new_schema: record.new_schema,
        new_name: record.new_name,
        view_retention: record.view_retention,
        archive_name: record.archive_name,
        column_aliases: record.column_aliases,
        grants_copied: record.grants_copied,
        view_sql: record.view_sql,
        expires_at: record.expires_at,
        drop_reason: record.drop_reason,
        run_id: record.run_id,
        created_at: record.created_at,
    }
}

/// The state facts of `copy`, in the copy's order, its work relations apart from the relations plans read; `has_consumption` when it was read with history.
pub fn preview_state_parts(copy: PreviewCopy, has_consumption: bool) -> WarehouseStateParts {
    let (work_relations, relations): (Vec<_>, Vec<_>) = copy
        .relations
        .into_iter()
        .partition(|record| record.work_relation);
    WarehouseStateParts {
        provenance: SyncedProvenance {
            synced_at: copy.synced_at,
            version: Some(copy.version),
        },
        relations: relations.into_iter().map(relation).collect(),
        fingerprints: copy
            .fingerprints
            .into_iter()
            .map(|record| StateFingerprint {
                location: location(record.state_database, record.state_schema),
                node_type: record.node_type,
                node_name: record.node_name,
                target_database: record.target_database,
                target_schema: record.target_schema,
                target_name: record.target_name,
                run_id: record.run_id,
                definition_hash: record.definition_hash,
                version_hash: record.version_hash,
                schema_fingerprint: record.schema_fingerprint,
                definition: record.definition,
                metadata_json: record.metadata_json,
                ts: record.ts,
            })
            .collect(),
        latest_runs: copy
            .latest_runs
            .into_iter()
            .map(|run| StateLatestRun {
                location: location(run.state_database, run.state_schema),
                node_type: run.node_type,
                node_name: run.node_name,
                run_id: run.run_id,
            })
            .collect(),
        observations: copy
            .observations
            .into_iter()
            .map(|record| StateObservation {
                location: location(record.state_database, record.state_schema),
                kind: record.kind,
                node: record.node,
                cursor_type: record.cursor_type,
                value: record.value,
                run_id: record.run_id,
                observed_at: record.observed_at,
            })
            .collect(),
        consumption: copy
            .consumption
            .into_iter()
            .map(|record| StateConsumption {
                location: location(record.state_database, record.state_schema),
                execution_id: record.execution_id,
                phase: record.phase,
                run_id: record.run_id,
                node_type: record.node_type,
                node_name: record.node_name,
                target_database: record.target_database,
                target_schema: record.target_schema,
                target_name: record.target_name,
                version_hash: record.version_hash,
                input_count: record.input_count,
                input_kind: record.input_kind,
                input_name: record.input_name,
                input_version: record.input_version,
                recorded_at: record.recorded_at,
            })
            .collect(),
        has_consumption,
        migrations: copy
            .migrations
            .map(|records| records.into_iter().map(state_migration).collect()),
        old_name_views: copy
            .old_name_views
            .map(|records| records.into_iter().map(state_old_name_view).collect()),
        work_relations: work_relations.into_iter().map(relation).collect(),
    }
}
