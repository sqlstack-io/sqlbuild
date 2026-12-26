//! The janitor cleanup plan: warehouse facts through adapter callbacks, decisions in Rust.

use std::collections::HashSet;
use std::time::Instant;

use pyo3::IntoPyObjectExt;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::{PyBool, PyDict, PyDictMethods};
use sqlbuild_analysis::janitor_planning::constants::OLD_NAME_VIEW_REASON;
use sqlbuild_analysis::janitor_planning::main::build_archive_name::build_archive_name;
use sqlbuild_analysis::janitor_planning::main::query_diff_artifact_name::query_diff_artifact_name;
use sqlbuild_analysis::janitor_planning::main::query_diff_artifact_parts::query_diff_artifact_parts;
use sqlbuild_analysis::review_command::constants::LEFTOVER_REVIEW_SCHEMA_AGE_DAYS;
use sqlbuild_python_planner::planner_warehouse::types::WarehouseReads;
use sqlbuild_host::entries::models::ExecutorHost;
use sqlbuild_python_base::invocation_phases::constants::{INSPECTED_PHASE, PLANNED_PHASE};
use sqlbuild_python_base::invocation_phases::main::phase_since::phase_since;
use sqlbuild_python_base::invocation_phases::main::start_phase::start_phase;
use sqlbuild_python_base::native_host::main::publish_invocation_phase::publish_invocation_phase;

use crate::bindings::_helpers::janitor::janitor_classification::Candidate;
use crate::bindings::_helpers::janitor::janitor_classification::Policy;
use crate::bindings::_helpers::janitor::janitor_classification::Protection;
use crate::bindings::_helpers::janitor::janitor_classification::SchemaClassification;
use crate::bindings::_helpers::janitor::janitor_classification::classify_target_schemas;
use crate::bindings::_helpers::janitor::janitor_classification::plan_archives;
use crate::bindings::_helpers::janitor::janitor_facts::Warehouse;
use crate::bindings::_helpers::janitor::janitor_facts::WarehouseFacts;
use crate::bindings::_helpers::janitor::janitor_facts::collect_target_schemas;
use crate::bindings::_helpers::janitor::janitor_facts::direct_state_prune_candidates;
use crate::bindings::_helpers::janitor::janitor_facts::gather_warehouse_facts;
use crate::bindings::_helpers::janitor::janitor_facts::query_diff_artifact_candidates;
use crate::bindings::_helpers::janitor::janitor_keys::Folded;
use crate::bindings::_helpers::janitor::janitor_keys::Key;
use crate::bindings::_helpers::janitor::janitor_keys::SchemaKey;
use crate::bindings::_helpers::janitor::janitor_keys::archive_timestamp;
use crate::bindings::_helpers::janitor::janitor_keys::days;
use crate::bindings::_helpers::janitor::janitor_keys::dedupe_schema_keys;
use crate::bindings::_helpers::janitor::janitor_keys::folded_schema;
use crate::bindings::_helpers::janitor::janitor_keys::integer;
use crate::bindings::_helpers::janitor::janitor_keys::now_utc;
use crate::bindings::_helpers::janitor::janitor_keys::optional;
use crate::bindings::_helpers::janitor::janitor_keys::record;
use crate::bindings::_helpers::janitor::janitor_keys::sorted_schemas;
use crate::bindings::_helpers::janitor::janitor_keys::text;
use crate::bindings::_helpers::janitor::janitor_keys::timestamp_fields;
use crate::bindings::_helpers::janitor::janitor_keys::tuple;
use crate::bindings::_helpers::janitor::janitor_keys::union_exact;
use crate::bindings::_helpers::janitor::janitor_old_names::OldNamePlanning;
use crate::bindings::_helpers::janitor::janitor_old_names::pending_migration_origins;
use crate::bindings::_helpers::janitor::janitor_old_names::plan_old_name_views;
use dagnet_python::bindings::models::KeywordArguments;
use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::boundary::main::within::within;
use sqlbuild_python_base::native_host::main::host_entry::host_entry;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::mapping_items::mapping_items;
use sqlbuild_python_project::native_host::main::target_location::target_location;
use sqlbuild_python_project::relation_naming::main::shared_error::shared_error;

const LIFECYCLE: ExecutorHost = ExecutorHost::OperationLifecycle;
/// Why the janitor leaves the target's `loader_schema` alone by default.
const LOADER_SCHEMA_SKIPPED_REASON: &str = "loader schema; set [janitor] prune_loader_schema = true to prune loaders' fingerprint history there";
/// What the janitor does in `loader_schema` under `prune_loader_schema`.
const LOADER_SCHEMA_PRUNED_REASON: &str =
    "loader schema; only loaders' fingerprint history is pruned, through loader_connection";

/// Settings of one janitor plan.
pub(crate) struct JanitorSettings {
    pub(crate) retention_days: i64,
    pub(crate) delete_tracked_only: bool,
    pub(crate) exclude_patterns: Vec<String>,
    pub(crate) direct_mode: bool,
    pub(crate) state_history_versions: i64,
    pub(crate) archive_retention_days: i64,
    pub(crate) early_old_name_view_drops: Vec<String>,
    /// The target's own `loader_schema`, which the janitor leaves alone by default.
    pub(crate) loader_schema: OwnTablesLocation,
    /// Prune loaders' fingerprint history in `loader_schema`, through `loader_connection`.
    pub(crate) prune_loader_schema: bool,
}

/// Plan records, such as candidates or skipped schemas.
type Records<'py> = Vec<Bound<'py, PyAny>>;

/// The `(database, schema)` SQLBuild keeps its own tables in for the target, when it has one.
pub(crate) type OwnTablesLocation = Option<(Option<String>, String)>;

/// Relations scanned or protected beyond the project's target schemas.
pub(crate) struct RelationScope {
    pub(crate) scan_keys: Vec<Key>,
    pub(crate) protected_keys: Vec<Key>,
    pub(crate) reasons: Vec<(Key, String)>,
}

fn keys_of(items: &Bound<'_, PyAny>) -> PyResult<Vec<Key>> {
    items.try_iter()?.map(|item| Key::of(&item?)).collect()
}

fn bool_value(py: Python<'_>, value: bool) -> Bound<'_, PyAny> {
    PyBool::new(py, value).to_owned().into_any()
}

fn int_field(py: Python<'_>, value: usize) -> PyResult<Bound<'_, PyAny>> {
    integer(py, i64::try_from(value).unwrap_or(i64::MAX))
}

/// Mark an operation lifecycle completed with its item count.
pub(crate) fn completed(lifecycle: &Bound<'_, PyAny>, item_count: usize) -> PyResult<()> {
    let py: Python<'_> = lifecycle.py();
    let metadata: Bound<'_, PyDict> = PyDict::new(py);
    metadata.set_item("item_count", item_count)?;
    let options: Bound<'_, PyDict> = PyDict::new(py);
    options.set_item("metadata", metadata)?;
    lifecycle.call_method("completed", (), Some(&options))?;
    Ok(())
}

fn protection(scope: &RelationScope) -> Protection {
    Protection {
        keys: scope.protected_keys.iter().map(Key::folded).collect(),
        reasons: scope
            .reasons
            .iter()
            .map(|(key, reason)| (key.folded(), reason.clone()))
            .collect(),
    }
}

fn protect(
    protection: Protection,
    pairs: impl IntoIterator<Item = (Folded, String)>,
) -> Protection {
    let Protection {
        mut keys,
        mut reasons,
    } = protection;
    for (key, reason) in pairs {
        keys.insert(key.clone());
        reasons.insert(key, reason);
    }
    Protection { keys, reasons }
}

fn scan_schemas(managed: &[SchemaKey], scope: &RelationScope) -> Vec<SchemaKey> {
    let mut seen: HashSet<Folded> = HashSet::new();
    let mut scoped_keys: Vec<SchemaKey> = Vec::new();
    for key in scope.protected_keys.iter().chain(&scope.scan_keys) {
        if seen.insert(key.folded()) {
            scoped_keys.push((key.database.clone(), key.schema.clone()));
        }
    }
    let scoped: Vec<SchemaKey> = union_exact(Vec::new(), scoped_keys);
    dedupe_schema_keys(
        sorted_schemas(managed)
            .into_iter()
            .chain(sorted_schemas(&scoped)),
    )
}

fn candidate_records<'py>(candidates: &[Candidate<'py>]) -> PyResult<Vec<Bound<'py, PyAny>>> {
    candidates.iter().map(Candidate::to_python).collect()
}

/// Review schemas whose markers the schema of SQLBuild's own tables holds and that outlived any review run.
fn review_schema_candidates<'py>(
    (project, own_schema): (&Bound<'py, PyAny>, Option<String>),
    warehouse: &Warehouse<'py>,
    now: &Bound<'py, PyAny>,
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    let py: Python<'py> = warehouse.py();
    let Some(schema) = own_schema else {
        return Ok(Vec::new());
    };
    let max_age: Bound<'py, PyAny> = days(py, LEFTOVER_REVIEW_SCHEMA_AGE_DAYS)?;
    if let Some(synced) = &warehouse.synced {
        let database: Option<String> = target_location(project, "effective_target_database")?;
        let leftovers: Vec<Bound<'py, PyAny>> = call_with(
            &host_entry(py, ExecutorHost::MarkedLeftoverReviewSchemas)?,
            &[
                (
                    "fingerprints",
                    synced.every_fingerprint(py, (database, schema.as_str()))?,
                ),
                ("now", now.clone()),
                ("max_age", max_age),
            ],
        )?
        .try_iter()?
        .collect::<PyResult<_>>()?;
        for leftover in &leftovers {
            let review: String = native_field(leftover, "schema")?.extract()?;
            synced.note_unknown(format!("whether review schema {review} still exists"));
        }
        return Ok(leftovers);
    }
    let leftovers: Bound<'py, PyAny> = call_with(
        &host_entry(py, ExecutorHost::LeftoverReviewSchemas)?,
        &[
            ("adapter", warehouse.adapter.clone()),
            ("connection", warehouse.connection.clone()),
            (
                "database",
                target_location(project, "effective_target_database")?.into_bound_py_any(py)?,
            ),
            ("schema", schema.into_bound_py_any(py)?),
            ("now", now.clone()),
            ("max_age", max_age),
        ],
    )?;
    leftovers.try_iter()?.collect()
}

/// The plan for a project whose target schemas list nothing beyond query-diff artifacts.
fn artifact_only_plan<'py>(
    (project, warehouse): (&Bound<'py, PyAny>, &Warehouse<'py>),
    settings: &JanitorSettings,
    (artifacts, artifact_skips, scanned): (Vec<Bound<'py, PyAny>>, Vec<Bound<'py, PyAny>>, usize),
    (review_schemas, state_prunes, now): (Records<'py>, Records<'py>, &Bound<'py, PyAny>),
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = warehouse.py();
    record(
        py,
        ExecutorHost::JanitorPlan,
        &[
            (
                "target_name",
                native_field(project, "effective_target_name")?,
            ),
            ("retention_days", integer(py, settings.retention_days)?),
            ("direct_mode", bool_value(py, settings.direct_mode)),
            (
                "archive_retention_days",
                integer(py, settings.archive_retention_days)?,
            ),
            ("query_diff_artifact_candidates", tuple(py, artifacts)?),
            ("direct_state_prune_candidates", tuple(py, state_prunes)?),
            ("review_schema_candidates", tuple(py, review_schemas)?),
            ("skipped_relations", tuple(py, artifact_skips)?),
            (
                "skipped_schemas",
                tuple(py, loader_schema_skips(py, settings)?)?,
            ),
            ("scanned_schema_count", int_field(py, scanned)?),
            (
                "age_metadata_supported",
                bool_value(py, warehouse.age_metadata_support()?),
            ),
            ("planned_at", now.clone()),
        ],
    )
}

/// Build the desired-versus-warehouse cleanup plan for the project's target schemas and the location of SQLBuild's own tables.
pub(crate) fn build_plan<'py>(
    (project, warehouse, own_tables): (&Bound<'py, PyAny>, &Warehouse<'py>, OwnTablesLocation),
    settings: &JanitorSettings,
    scope: &RelationScope,
) -> PyResult<(Bound<'py, PyAny>, Instant)> {
    let py: Python<'py> = warehouse.py();
    let started: Instant = start_phase(py, INSPECTED_PHASE)?;
    let managed: Vec<SchemaKey> = collect_target_schemas(project)?;
    let loader_schema: Option<SchemaKey> = settings
        .loader_schema
        .clone()
        .map(|(database, schema)| (database, Some(schema)));
    let target_schemas: Vec<SchemaKey> = scan_schemas(&managed, scope)
        .into_iter()
        .filter(|key| {
            loader_schema
                .as_ref()
                .is_none_or(|loader| folded_schema(loader) != folded_schema(key))
        })
        .collect();
    let loader_prunes: Vec<Bound<'py, PyAny>> = match (&loader_schema, settings.prune_loader_schema)
    {
        (Some(loader), true) => direct_state_prune_candidates(
            warehouse,
            (std::slice::from_ref(loader), true),
            settings.state_history_versions,
        )?,
        _ => Vec::new(),
    };
    let mut artifact_schemas: Vec<(Option<String>, String)> = Vec::new();
    let mut push_artifact_schema = |database: Option<String>, schema: String| {
        if !artifact_schemas.contains(&(database.clone(), schema.clone())) {
            artifact_schemas.push((database, schema));
        }
    };
    for (database, schema) in &target_schemas {
        if let Some(schema) = schema {
            push_artifact_schema(database.clone(), schema.clone());
        }
    }
    let own_schema: Option<String> = own_tables.as_ref().map(|(_, schema)| schema.clone());
    let prune_schemas: Vec<SchemaKey> = dedupe_schema_keys(
        target_schemas.iter().cloned().chain(
            own_tables
                .clone()
                .map(|(database, schema)| (database, Some(schema))),
        ),
    );
    if let Some((database, schema)) = own_tables {
        push_artifact_schema(database, schema);
    }
    let now: Bound<'py, PyAny> = now_utc(py)?;
    let (artifacts, artifact_skips) =
        query_diff_artifact_candidates(warehouse, &artifact_schemas, &now)?;
    let review_schemas: Vec<Bound<'py, PyAny>> =
        review_schema_candidates((project, own_schema), warehouse, &now)?;
    if target_schemas.is_empty() {
        let scanned: usize = artifact_schemas.len();
        let mut state_prunes: Vec<Bound<'py, PyAny>> = direct_state_prune_candidates(
            warehouse,
            (&prune_schemas, false),
            settings.state_history_versions,
        )?;
        state_prunes.extend(loader_prunes);
        publish_invocation_phase(py, &phase_since(INSPECTED_PHASE, started))?;
        let inspected: Instant = start_phase(py, PLANNED_PHASE)?;
        return Ok((
            artifact_only_plan(
                (project, warehouse),
                settings,
                (artifacts, artifact_skips, scanned),
                (review_schemas, state_prunes, &now),
            )?,
            inspected,
        ));
    }
    let lifecycle: Bound<'py, PyAny> = host_entry(py, LIFECYCLE)?;
    let options: Bound<'py, PyDict> = PyDict::new(py);
    options.set_item("operation_kind", "janitor")?;
    options.set_item("operation_name", "janitor_warehouse_inspection")?;
    let (facts, state_prunes): (WarehouseFacts<'py>, Vec<Bound<'py, PyAny>>) =
        within(&lifecycle.call((), Some(&options))?, |inspection| {
            let facts: WarehouseFacts<'py> = gather_warehouse_facts(
                (project, warehouse),
                &target_schemas,
                settings.delete_tracked_only,
            )?;
            let mut prunes: Vec<Bound<'py, PyAny>> = direct_state_prune_candidates(
                warehouse,
                (&prune_schemas, false),
                settings.state_history_versions,
            )?;
            prunes.extend(loader_prunes);
            completed(inspection, target_schemas.len())?;
            Ok((facts, prunes))
        })?;
    publish_invocation_phase(py, &phase_since(INSPECTED_PHASE, started))?;
    let inspected: Instant = start_phase(py, PLANNED_PHASE)?;
    let old_names: OldNamePlanning<'py> = plan_old_name_views(
        (project, warehouse),
        (&managed, &facts.relations),
        (&settings.early_old_name_view_drops, &now),
    )?;
    let protection: Protection = protect(
        protection(scope),
        old_names
            .keys
            .iter()
            .map(|key| (key.clone(), OLD_NAME_VIEW_REASON.to_owned())),
    );
    let pending: Vec<(Folded, String)> =
        pending_migration_origins(project, (&facts.relations, &managed))?
            .into_iter()
            .filter(|(key, _)| !old_names.keys.contains(key))
            .collect();
    let protection: Protection = protect(protection, pending);
    let age_supported: bool = warehouse.age_metadata_support()?;
    let policy = Policy {
        exclude_patterns: &settings.exclude_patterns,
        delete_tracked_only: settings.delete_tracked_only,
        retention_days: settings.retention_days,
        direct_mode: settings.direct_mode,
    };
    let schemas: SchemaClassification<'py> = classify_target_schemas(
        (warehouse, &facts),
        (&target_schemas, &managed),
        (&protection, &policy),
        &now,
    )?;
    let archives = plan_archives(
        (warehouse, &facts),
        (&schemas, &managed),
        (&policy, settings.archive_retention_days),
        &now,
    )?;
    let mut skipped: Vec<Bound<'py, PyAny>> = Vec::new();
    for relation in &schemas.skipped {
        if query_diff_artifact_parts(&relation.key.name).is_none()
            && !old_names.keys.contains(&relation.key.folded())
        {
            skipped.push(relation.record.clone());
        }
    }
    skipped.extend(archives.skipped);
    skipped.extend(artifact_skips);
    let scanned: Vec<SchemaKey> = union_exact(
        target_schemas.clone(),
        artifact_schemas
            .into_iter()
            .map(|(database, schema)| (database, Some(schema))),
    );
    record(
        py,
        ExecutorHost::JanitorPlan,
        &[
            (
                "target_name",
                native_field(project, "effective_target_name")?,
            ),
            ("retention_days", integer(py, settings.retention_days)?),
            ("direct_mode", bool_value(py, settings.direct_mode)),
            (
                "archive_retention_days",
                integer(py, settings.archive_retention_days)?,
            ),
            (
                "candidates",
                tuple(py, candidate_records(&schemas.candidates)?)?,
            ),
            (
                "archive_candidates",
                tuple(py, archives.archive_candidates)?,
            ),
            (
                "archive_deletion_candidates",
                tuple(py, archives.deletions)?,
            ),
            ("retained_archives", tuple(py, archives.retained)?),
            ("query_diff_artifact_candidates", tuple(py, artifacts)?),
            ("direct_state_prune_candidates", tuple(py, state_prunes)?),
            ("review_schema_candidates", tuple(py, review_schemas)?),
            ("skipped_relations", tuple(py, skipped)?),
            (
                "skipped_schemas",
                tuple(
                    py,
                    schemas
                        .skipped_schemas
                        .into_iter()
                        .chain(loader_schema_skips(py, settings)?),
                )?,
            ),
            ("blocked_schemas", tuple(py, archives.blocked_schemas)?),
            ("old_name_views", old_names.planning),
            ("scanned_schema_count", int_field(py, scanned.len())?),
            ("age_metadata_supported", bool_value(py, age_supported)),
            ("planned_at", now),
        ],
    )
    .map(|plan| (plan, inspected))
}

fn reasons_of(value: &Bound<'_, PyAny>) -> PyResult<Vec<(Key, String)>> {
    if value.is_none() {
        return Ok(Vec::new());
    }
    let mut reasons: Vec<(Key, String)> = Vec::new();
    for item in mapping_items(value)?.try_iter()? {
        let (key, reason): (Bound<'_, PyAny>, String) = item?.extract()?;
        reasons.push((Key::of(&key)?, reason));
    }
    Ok(reasons)
}

fn optional_keys(value: &Bound<'_, PyAny>) -> PyResult<Vec<Key>> {
    if value.is_none() {
        return Ok(Vec::new());
    }
    keys_of(value)
}

fn value_or<'py, T: pyo3::prelude::FromPyObjectOwned<'py>>(
    arguments: &KeywordArguments<'py>,
    name: &str,
    default: T,
) -> PyResult<T> {
    if arguments.passed(name)? {
        return arguments.value(name)?.extract().map_err(Into::into);
    }
    Ok(default)
}

/// Build the janitor cleanup plan; adapter reads stay adapter callbacks in the executor's order.
#[pyfunction]
#[pyo3(name = "build_janitor_plan", signature = (**options))]
pub(crate) fn build_janitor_plan_binding<'py>(
    py: Python<'py>,
    options: Option<Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let arguments: KeywordArguments<'py> = KeywordArguments::read(
        py,
        "build_janitor_plan",
        options,
        (
            &["project", "adapter", "connection", "retention_days"],
            &[
                "delete_tracked_only",
                "exclude_patterns",
                "direct_mode",
                "state_history_versions",
                "archive_retention_days",
                "early_old_name_view_drops",
                "scan_relation_keys",
                "protected_relation_keys",
                "protected_relation_reasons",
            ],
        ),
    )?;
    let scope = RelationScope {
        scan_keys: optional_keys(&arguments.value("scan_relation_keys")?)?,
        protected_keys: optional_keys(&arguments.value("protected_relation_keys")?)?,
        reasons: reasons_of(&arguments.value("protected_relation_reasons")?)?,
    };
    let settings = JanitorSettings {
        retention_days: arguments.value("retention_days")?.extract()?,
        delete_tracked_only: value_or(&arguments, "delete_tracked_only", true)?,
        exclude_patterns: value_or(&arguments, "exclude_patterns", Vec::new())?,
        direct_mode: value_or(&arguments, "direct_mode", true)?,
        state_history_versions: value_or(&arguments, "state_history_versions", 20)?,
        archive_retention_days: value_or(&arguments, "archive_retention_days", 14)?,
        early_old_name_view_drops: value_or(&arguments, "early_old_name_view_drops", Vec::new())?,
        loader_schema: None,
        prune_loader_schema: false,
    };
    let warehouse = Warehouse {
        adapter: arguments.value("adapter")?,
        connection: arguments.value("connection")?,
        synced: None,
    };
    let project: Bound<'py, PyAny> = arguments.value("project")?;
    let own_tables: OwnTablesLocation = target_location(&project, "effective_target_schema")?
        .map(|schema| {
            Ok::<_, pyo3::PyErr>((
                target_location(&project, "effective_target_database")?,
                schema,
            ))
        })
        .transpose()?;
    build_plan((&project, &warehouse, own_tables), &settings, &scope).map(|(plan, _)| plan)
}

/// The target's `loader_schema` as a skipped schema, saying whether loaders' fingerprint history is pruned there.
fn loader_schema_skips<'py>(
    py: Python<'py>,
    settings: &JanitorSettings,
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    let Some((database, schema)) = &settings.loader_schema else {
        return Ok(Vec::new());
    };
    let reason: &str = if settings.prune_loader_schema {
        LOADER_SCHEMA_PRUNED_REASON
    } else {
        LOADER_SCHEMA_SKIPPED_REASON
    };
    Ok(vec![record(
        py,
        ExecutorHost::JanitorSkippedSchema,
        &[
            ("database", optional(py, database.as_deref())?),
            ("schema", text(py, schema)),
            ("source_names", tuple(py, Vec::<Bound<'py, PyAny>>::new())?),
            ("reason", text(py, reason)),
        ],
    )?])
}

/// A strict archive name the janitor expires by its embedded UTC timestamp.
#[pyfunction]
#[pyo3(signature = (*, original_name, archived_at, identifier_limit, kind = None))]
pub(crate) fn build_janitor_archive_name(
    original_name: &str,
    archived_at: &Bound<'_, PyAny>,
    identifier_limit: i64,
    kind: Option<&str>,
) -> PyResult<String> {
    build_archive_name(
        (
            original_name,
            timestamp_fields(&archive_timestamp(archived_at)?)?,
        ),
        identifier_limit,
        kind,
    )
    .map_err(|message| shared_error(archived_at.py(), message))
}

/// The reserved relation name of one run's query-diff artifact side.
#[pyfunction]
#[pyo3(signature = (*, run_id, side))]
pub(crate) fn build_query_diff_artifact_name(run_id: &str, side: &str) -> String {
    query_diff_artifact_name(run_id, side)
}

/// The run id and folded side of a strict query-diff artifact name, or `None`.
#[pyfunction]
#[pyo3(signature = (name, /))]
pub(crate) fn parse_query_diff_artifact_name(name: &str) -> Option<(String, String)> {
    query_diff_artifact_parts(name)
}
