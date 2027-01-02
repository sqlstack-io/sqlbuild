//! The warehouse inspection phase: snapshot, migrations and inspection relations in one pass.

use crate::planner_entries::main::entries::planner_relations_context::planner_relations_context;
use crate::planner_entries::models::RelationsRequest;
use crate::planner_migrations::main::plan_column_migrations::plan_column_migrations;
use crate::planner_migrations::main::plan_model_migrations::plan_model_migrations;
use crate::planner_migrations::main::plan_old_name_views::plan_old_name_views as plan_old_name_migration_views;
use crate::planner_migrations::models::ColumnMigrationInputs;
use crate::planner_migrations::models::MigrationPhase;
use crate::planner_phases::_helpers::inputs::contexts::class_field;
use crate::planner_phases::_helpers::inputs::runtime::runtime_field;
use crate::planner_phases::_helpers::outputs::buildability::end_audits;
use crate::planner_phases::main::inputs::runtime_dialect::runtime_dialect;
use crate::planner_phases::main::inputs::runtime_reads::runtime_reads;
use crate::planner_phases::main::rebuilds::effectively_full_refreshed_model_names::effectively_full_refreshed_model_names;
use crate::planner_phases::models::FullRefreshRequest;
use crate::planner_phases::models::{PlannerRuntime, PlannerWarehouseState};
use crate::planner_strategy::main::cursor_inputs::runtime_producer_keys::runtime_producer_keys;
use crate::planner_warehouse::main::inspection::warehouse_snapshot::warehouse_snapshot;
use crate::planner_warehouse::main::sources::deferred_source_relations::deferred_source_relations;
use crate::planner_warehouse::models::MigrationFingerprintCache;
use crate::planner_warehouse::models::SnapshotRequest;
use pyo3::prelude::{Bound, Py, PyAny, PyAnyMethods, PyResult};
use pyo3::types::{PyDict, PyDictMethods, PyTuple};
use sqlbuild_python_base::invocation_phases::constants::INSPECTED_PHASE;
use sqlbuild_python_base::invocation_phases::main::phase_since::phase_since;
use sqlbuild_python_base::invocation_phases::main::start_phase::start_phase;
use sqlbuild_python_base::native_host::main::publish_invocation_phase::publish_invocation_phase;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::RecordId;
use sqlbuild_python_project::graph::main::project::compiled_graph_keys::compiled_graph_keys;
use sqlbuild_python_project::planner_phases::main::native::native;
use sqlbuild_python_project::planner_scope::main::scope_data::scope_data;
use sqlbuild_python_project::planner_scope::models::PlannerScopeResolution;

fn progress(runtime: &Bound<'_, PyAny>, message: &str) -> PyResult<()> {
    let on_progress = runtime_field(runtime, |runtime| &runtime.on_progress)?;
    if !on_progress.is_none() {
        on_progress.call1((message,))?;
    }
    Ok(())
}

pub(crate) fn gather_planner_warehouse_state<'py>(
    runtime: &Bound<'py, PyAny>,
    scopes: &Bound<'py, PyAny>,
    overrides: &Bound<'py, PyAny>,
    deferral: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let py = runtime.py();
    let started = start_phase(py, INSPECTED_PHASE)?;
    let project = runtime_field(runtime, |runtime| &runtime.project)?;
    let fingerprints = Py::new(
        py,
        MigrationFingerprintCache::open(py, Some(native_field(&project, "compile_cache_dir")?))?,
    )?
    .into_bound(py)
    .into_any();
    progress(runtime, "Inspecting warehouse state...")?;
    let selected_scope = class_field(scopes, |s: &PlannerScopeResolution| &s.selected_scope)?;
    let full_refresh: FullRefreshRequest = FullRefreshRequest::of(overrides)?;
    let config = runtime_field(runtime, |runtime| &runtime.project_config)?;
    let cursor_scope = native(
        py,
        RecordId::CursorSnapshotScope,
        &[
            (
                "model_keys",
                native_field(&selected_scope, "selected_keys")?,
            ),
            (
                "runtime_producer_keys",
                runtime_producer_keys(&selected_scope)?,
            ),
            (
                "invocation_time",
                runtime_field(runtime, |runtime| &runtime.invocation_time)?,
            ),
            (
                "start_cursor_config",
                if config.is_none() {
                    py.None().into_bound(py)
                } else {
                    native_field(&native_field(&config, "cursors")?, "start")?
                },
            ),
            (
                "cursor_overrides",
                native_field(overrides, "cursor_overrides")?,
            ),
        ],
    )?;
    let reads = runtime_reads(runtime)?;
    let stale_scope = scope_data(&class_field(scopes, |s: &PlannerScopeResolution| {
        &s.stale_warning_scope
    })?)?;
    let audit_reads = end_audits(&project, &*scope_data(&selected_scope)?)?
        .into_iter()
        .flat_map(|audit| audit.reads)
        .map(|read| (read.kind, read.name));
    let stale_keys = compiled_graph_keys(
        py,
        stale_scope
            .names
            .iter()
            .map(|(_, key)| key.clone())
            .chain(audit_reads)
            .collect(),
    )?
    .into_any();
    let snapshot = warehouse_snapshot(&SnapshotRequest {
        project: project.clone(),
        dialect: runtime_dialect(runtime)?,
        reads: reads.clone(),
        selected_keys: stale_keys,
        full_refresh: false,
        full_refresh_model_names: effectively_full_refreshed_model_names(&project, &full_refresh)?,
        on_progress: runtime_field(runtime, |runtime| &runtime.on_progress)?,
        deferred_locations: native_field(deferral, "deferred_locations")?,
        deferred_source_relations: deferred_source_relations(
            (&project, &native_field(&selected_scope, "selected_keys")?),
            (
                &config,
                &runtime_field(runtime, |runtime| &runtime.local_config)?,
            ),
            deferral,
            runtime_dialect(runtime)?.as_any(),
        )?,
        cursor_scope,
        node_results_locations: runtime
            .cast::<PlannerRuntime>()?
            .get()
            .node_results_locations
            .clone(),
        own_tables_location: runtime
            .cast::<PlannerRuntime>()?
            .get()
            .own_tables_location
            .clone(),
    })?;
    let phase = MigrationPhase {
        runtime: runtime.clone(),
        scope: selected_scope.clone(),
        snapshot: snapshot.clone(),
        overrides: overrides.clone(),
        deferral: deferral.clone(),
    };
    let migrations = plan_model_migrations(&phase, &fingerprints)?;
    fingerprints.call_method0("persist")?;
    let inspection_relations = planner_relations_context(RelationsRequest {
        project: project.clone(),
        dialect: runtime_dialect(runtime)?,
        reads: Some(reads),
        scope: class_field(scopes, |s: &PlannerScopeResolution| &s.inspection_scope)?,
        deferral: deferral.clone(),
        project_config: config,
        local_config: runtime_field(runtime, |runtime| &runtime.local_config)?,
        known_source_columns: py.None().into_bound(py),
        relation_keys: py.None().into_bound(py),
    })?;
    let physical = PyDict::new(py);
    for entry in &migrations.entries {
        if native_field(&native_field(entry, "decision")?, "moves_data")?.is_truthy()? {
            let origin = native_field(entry, "origin")?;
            let qualified = native_field(&origin, "qualified_name")?;
            physical.set_item(
                native_field(entry, "model_name")?,
                if qualified.is_truthy()? {
                    qualified
                } else {
                    native_field(&origin, "name")?
                },
            )?;
        }
    }
    let columns = plan_column_migrations(
        &MigrationPhase {
            snapshot: migrations.snapshot.clone(),
            ..phase
        },
        &ColumnMigrationInputs {
            full_refresh_model_names: effectively_full_refreshed_model_names(
                &project,
                &full_refresh,
            )?,
            physical_relations: physical.into_any(),
            source_columns: native_field(&inspection_relations, "source_warehouse_columns")?,
        },
    )?;
    let migration_entries = PyTuple::new(py, &migrations.entries)?.into_any();
    let column_entries = PyTuple::new(py, &columns.entries)?.into_any();
    let old_names = plan_old_name_migration_views(
        &MigrationPhase {
            runtime: runtime.clone(),
            scope: selected_scope,
            snapshot,
            overrides: overrides.clone(),
            deferral: deferral.clone(),
        },
        (&migration_entries, &column_entries),
    )?;
    publish_invocation_phase(py, &phase_since(INSPECTED_PHASE, started))?;
    if !runtime_field(runtime, |runtime| &runtime.on_progress)?.is_none() {
        progress(
            runtime,
            &format!(
                "Inspected warehouse state. ({:.2}s)",
                started.elapsed().as_secs_f64()
            ),
        )?;
        progress(runtime, "Generating plan...")?;
    }
    let mut warnings: Vec<_> = migrations.warnings;
    warnings.extend(columns.warnings);
    warnings.extend(old_names.warnings);
    Ok(Bound::new(
        py,
        PlannerWarehouseState {
            snapshot: columns.snapshot.unbind(),
            inspection_relations: inspection_relations.unbind(),
            migration_entries: migration_entries.unbind(),
            migration_warnings: PyTuple::new(py, warnings)?.into_any().unbind(),
            column_migration_entries: column_entries.unbind(),
            column_rename_hints: PyTuple::new(py, columns.hints)?.into_any().unbind(),
            old_name_view_entries: old_names.entries.unbind(),
            old_name_views: old_names.views.unbind(),
            migration_fingerprints: fingerprints.unbind(),
        },
    )?
    .into_any())
}
