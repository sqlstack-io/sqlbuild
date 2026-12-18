//! `PlanOutput` assembly from planned model entries, seeds, sources, functions, audits and tests.

use crate::planner_entries::_helpers::entries::comments::seed_comments;
use crate::planner_entries::_helpers::entries::model_entries::scope_overlaps;
use crate::planner_entries::_helpers::entries::values::{
    error_of, native, none, planner_model, planner_type, string,
};
use crate::planner_entries::_helpers::plans::audit_gates::audit_gates;
use crate::planner_entries::_helpers::plans::connection_functions::connection_function_entries;
use crate::planner_entries::_helpers::plans::load_entries::{PlannedLoads, planned_loads};
use crate::planner_entries::models::PlanOutputInputs;
use crate::planner_resolution::main::references::resolve_function_sql::resolve_function_sql;
use crate::planner_resolution::models::Resolution;
use crate::planner_strategy::main::audit_entries::build_selected_audit_entries::build_selected_audit_entries;
use crate::planner_strategy::main::model_entries::extract_seed_columns::extract_seed_columns;
use pyo3::exceptions::PyException;
use pyo3::prelude::Py;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::PyTupleMethods;
use pyo3::types::{PyDict, PyDictMethods, PyFrozenSet, PyList, PyTuple};
use sqlbuild_core::models::SqlValue;
use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::boundary::main::keywords::keywords;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::native_host::main::write_console::write_console;
use sqlbuild_python_base::native_host::models::Dialect;
use sqlbuild_python_base::native_host::types::Syntax;
use sqlbuild_python_base::records::main::construct::record_class::record_class;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::mapping_get::mapping_get;
use sqlbuild_python_base::records::main::fields::replaced_keywords::replaced_keywords;
use sqlbuild_python_base::records::types::ErrorId;
use sqlbuild_python_base::records::types::RecordId;
use sqlbuild_python_front::authored_values::main::sql_value::sql_value;
use sqlbuild_python_front::authored_values::models::SqlValueClasses;
use sqlbuild_python_front::sqltext::main::render_run_status::render_run_status;
use sqlbuild_python_project::compiled_project::models::NativeCompiledProject;
use sqlbuild_python_project::compiled_views::main::project::sql_tests::sql_tests;
use sqlbuild_python_project::compiled_views::models::NativeProjectView;
use sqlbuild_python_project::planner_phases::main::object::object;
use sqlbuild_python_project::planner_scope::main::build_source_load_entries::build_source_load_entries;
use sqlbuild_python_project::planner_scope::main::scope_data::scope_data;
use sqlbuild_python_project::planner_scope::main::upstream_loader_dependency_names::upstream_loader_dependency_names;
use sqlbuild_python_project::planner_strategy::main::planning_context::planning_context;
use sqlbuild_python_project::resource_views::main::function_reads::arguments::arguments;
use sqlbuild_python_project::resource_views::main::function_reads::dataframe::dataframe;
use sqlbuild_python_project::resource_views::main::function_reads::entry_point::entry_point;
use sqlbuild_python_project::resource_views::main::function_reads::fingerprint_destination::fingerprint_destination;
use sqlbuild_python_project::resource_views::main::function_reads::language::language;
use sqlbuild_python_project::resource_views::main::function_reads::packages::packages;
use sqlbuild_python_project::resource_views::main::function_reads::relative_path::relative_path;
use sqlbuild_python_project::resource_views::main::function_reads::return_columns::return_columns;
use sqlbuild_python_project::resource_views::main::function_reads::returns::returns;
use sqlbuild_python_project::resource_views::main::function_reads::runtime_version::runtime_version;
use sqlbuild_python_project::resource_views::main::function_reads::source_file_path::source_file_path;
use sqlbuild_python_project::resource_views::main::seed_reads::schema_entry::schema_entry;
use sqlbuild_python_project::resource_views::main::seed_reads::seed_file::seed_file;
use sqlbuild_python_project::sql_test_glue::main::assemble_sql_test_plans::assemble_sql_test_plans;
use sqlbuild_python_project::sql_test_glue::models::SqlTestAssembly;
use std::collections::HashSet;
use std::sync::{Arc, OnceLock};

/// The stream a location's log reads, told once per publication how planning every SQL test went.
const STDERR: &str = "stderr";

const LOADER_CONSUMER: &str = "loader";
const HOOK_CONSUMER: &str = "hook";
const MATERIALIZATION_CONSUMER: &str = "custom materialization";

fn tuple_of<'py>(py: Python<'py>, items: Vec<Bound<'py, PyAny>>) -> PyResult<Bound<'py, PyAny>> {
    Ok(PyTuple::new(py, items)?.into_any())
}

/// `hooks` with `__run_failed()` in each SQL hook bound to `failed`, so the executor only picks a variant.
fn with_run_status<'py>(
    hooks: &Bound<'py, PyAny>,
    (dialect, syntax): (&Bound<'py, Dialect>, &Bound<'py, PyAny>),
    failed: bool,
) -> PyResult<Bound<'py, PyAny>> {
    let py = hooks.py();
    let value = sql_value(&SqlValue::Boolean(failed), &SqlValueClasses::load(py)?)?;
    let literal: String =
        call_with(&dialect.syntax("render_typed_scalar")?, &[("value", value)])?.extract()?;
    let sql = record_class(py, RecordId::SqlHookEntry)?;
    let mut entries: Vec<Bound<'py, PyAny>> = Vec::new();
    for entry in hooks.try_iter()? {
        let entry = entry?;
        if !entry.is_instance(&sql)? {
            entries.push(entry);
            continue;
        }
        let statement: String = native_field(&entry, "statement")?.extract()?;
        let changes = PyDict::new(py);
        changes.set_item(
            "statement",
            render_run_status(&statement, syntax, &literal)?,
        )?;
        entries.push(replaced_keywords(&entry, &changes)?);
    }
    tuple_of(py, entries)
}

/// `mapping.get(key)` for an optional mapping.
fn optional_get<'py>(
    mapping: &Bound<'py, PyAny>,
    key: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    if mapping.is_truthy()? {
        return mapping_get(mapping, key);
    }
    Ok(none(mapping.py()))
}

fn optional_get_or<'py>(
    mapping: &Bound<'py, PyAny>,
    key: &Bound<'py, PyAny>,
    default: &str,
) -> PyResult<Bound<'py, PyAny>> {
    let value = optional_get(mapping, key)?;
    if value.is_none() {
        return Ok(string(mapping.py(), default));
    }
    Ok(value)
}

fn by_name<'py>(items: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyDict>> {
    let lookup = PyDict::new(items.py());
    for item in items.try_iter()? {
        let item = item?;
        lookup.set_item(native_field(&item, "name")?, item)?;
    }
    Ok(lookup)
}

/// The plan reason for one selected seed.
fn seed_plan_reason<'py>(
    seed_name: &Bound<'py, PyAny>,
    expected_version_hash: &Bound<'py, PyAny>,
    snapshot: &Bound<'py, PyAny>,
    seed_plan_reasons: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let py = seed_name.py();
    let reason = optional_get(seed_plan_reasons, seed_name)?;
    if !reason.is_none() {
        return Ok(reason);
    }
    if !native_field(snapshot, "existing_relations")?.contains(seed_name)? {
        return planner_type(py, RecordId::PlanReason, "FIRST_RUN");
    }
    let fingerprint = native_field(&native_field(snapshot, "fingerprints")?, "seeds")?
        .call_method1("get", (seed_name,))?;
    if fingerprint.is_none() {
        return planner_type(py, RecordId::PlanReason, "FIRST_RUN");
    }
    if !expected_version_hash.is_none()
        && native_field(&fingerprint, "version_hash")?.ne(expected_version_hash)?
    {
        return planner_type(py, RecordId::PlanReason, "CONFIG_CHANGED");
    }
    planner_type(py, RecordId::PlanReason, "NO_CHANGE")
}

fn seed_entries<'py>(
    project: &Bound<'py, PyAny>,
    snapshot: &Bound<'py, PyAny>,
    selected_keys: &Bound<'py, PyAny>,
    extras: &Bound<'py, PyAny>,
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    let py = project.py();
    let version_hashes = native_field(extras, "seed_version_hashes")?;
    let metadata_jsons = native_field(extras, "seed_metadata_jsons")?;
    let plan_reasons = native_field(extras, "seed_plan_reasons")?;
    let mut entries: Vec<Bound<'py, PyAny>> = Vec::new();
    for seed in
        sqlbuild_python_project::compiled_views::main::project::seeds::seeds(project)?.try_iter()?
    {
        let seed = seed?;
        if !selected_keys
            .contains(sqlbuild_python_project::resource_views::main::seed_reads::key::key(&seed)?)?
        {
            continue;
        }
        let name = sqlbuild_python_project::resource_views::main::seed_reads::name::name(&seed)?;
        let [table_comment, column_comments] = seed_comments(
            project,
            &seed,
            native_field(snapshot, "column_dialect")?
                .extract::<Option<String>>()?
                .as_deref(),
        )?;
        entries.push(planner_model(
            py,
            RecordId::SeedPlanEntry,
            &[
                table_comment,
                column_comments,
                ("key", sqlbuild_python_project::resource_views::main::seed_reads::key::key(&seed)?),
                ("name", name.clone()),
                ("destination", sqlbuild_python_project::resource_views::main::seed_reads::destination::destination(&seed)?),
                (
                    "file_path",
                    native_field(&seed_file(&seed)?, "file_path")?,
                ),
                ("columns", object(py, extract_seed_columns(&seed)?)?),
                (
                    "csv_settings",
                    native_field(&schema_entry(&seed)?, "csv_settings")?,
                ),
                (
                    "fingerprint_definition",
                    optional_get_or(&metadata_jsons, &name, "")?,
                ),
                (
                    "fingerprint_version_hash",
                    optional_get_or(&version_hashes, &name, "")?,
                ),
                (
                    "fingerprint_metadata_json",
                    optional_get_or(&metadata_jsons, &name, "{}")?,
                ),
                (
                    "reason",
                    seed_plan_reason(
                        &name,
                        &optional_get(&version_hashes, &name)?,
                        snapshot,
                        &plan_reasons,
                    )?,
                ),
            ],
        )?);
    }
    Ok(entries)
}

fn provider_usages<'py>(
    provider_usages: &Bound<'py, PyAny>,
    consumer_kind: &str,
    consumer_name: &Bound<'py, PyAny>,
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    let py = consumer_name.py();
    let mut usages: Vec<Bound<'py, PyAny>> = Vec::new();
    for usage in provider_usages.try_iter()? {
        let usage = usage?;
        usages.push(native(
            py,
            RecordId::PlanProviderUsage,
            &[
                ("provider_name", native_field(&usage, "provider_name")?),
                ("consumer_kind", string(py, consumer_kind)),
                ("consumer_name", consumer_name.clone()),
                ("parameter_name", native_field(&usage, "parameter_name")?),
                (
                    "annotation_class_name",
                    native_field(&usage, "annotation_class_name")?,
                ),
                (
                    "annotation_module",
                    native_field(&usage, "annotation_module")?,
                ),
            ],
        )?);
    }
    Ok(usages)
}

fn hook_provider_usages<'py>(
    entries: impl IntoIterator<Item = Bound<'py, PyAny>>,
    hook_by_name: &Bound<'py, PyDict>,
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    let py = hook_by_name.py();
    let mut usages: Vec<Bound<'py, PyAny>> = Vec::new();
    let python_hook = record_class(py, RecordId::PythonHookEntry)?;
    let mut hooks: Vec<Bound<'py, PyAny>> = Vec::new();
    for hook_entry in entries {
        if hook_entry.is_none() {
            continue;
        }
        if hook_entry.is_instance_of::<PyList>() || hook_entry.is_instance_of::<PyTuple>() {
            for hook in hook_entry.try_iter()? {
                hooks.push(hook?);
            }
        } else {
            hooks.push(hook_entry);
        }
    }
    for hook in hooks {
        if !hook.is_instance(&python_hook)? {
            continue;
        }
        let Some(discovered) = hook_by_name.get_item(native_field(&hook, "name")?)? else {
            continue;
        };
        usages.extend(provider_usages(
            &native_field(&discovered, "provider_usages")?,
            HOOK_CONSUMER,
            &native_field(&discovered, "name")?,
        )?);
    }
    Ok(usages)
}

/// Provider usages of the planned loaders, hooks and custom materializations, in plan order.
fn plan_provider_usages<'py>(
    project: &Bound<'py, PyAny>,
    model_entries: &Bound<'py, PyAny>,
    source_load_entries: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let py = project.py();
    let mut usages: Vec<Bound<'py, PyAny>> = Vec::new();
    let loader_by_name = by_name(&native_field(project, "loader_functions")?)?;
    for entry in source_load_entries.try_iter()? {
        let Some(loader) = loader_by_name.get_item(native_field(&entry?, "loader")?)? else {
            continue;
        };
        usages.extend(provider_usages(
            &native_field(&loader, "provider_usages")?,
            LOADER_CONSUMER,
            &native_field(&loader, "name")?,
        )?);
    }
    let hook_by_name = by_name(&native_field(project, "hook_functions")?)?;
    let run_hooks = native_field(project, "run_hooks")?.cast_into::<PyDict>()?;
    usages.extend(hook_provider_usages(
        run_hooks.iter().map(|(_, hooks)| hooks),
        &hook_by_name,
    )?);
    let materialization_by_name = by_name(&native_field(project, "materialization_files")?)?;
    for entry in model_entries.try_iter()? {
        let entry = entry?;
        usages.extend(hook_provider_usages(
            [
                native_field(&entry, "pre_hooks")?,
                native_field(&entry, "post_hooks")?,
            ],
            &hook_by_name,
        )?);
        let custom = native_field(&entry, "custom_materialization_name")?;
        if custom.is_none() {
            continue;
        }
        let Some(materialization) = materialization_by_name.get_item(custom)? else {
            continue;
        };
        usages.extend(provider_usages(
            &native_field(&materialization, "provider_usages")?,
            MATERIALIZATION_CONSUMER,
            &native_field(&materialization, "name")?,
        )?);
    }
    tuple_of(py, usages)
}

/// Fail when a selected loader depends on an unselected intermediate loader with no target.
fn require_intermediate_loader_targets<'py>(
    project: &Bound<'py, PyAny>,
    snapshot: &Bound<'py, PyAny>,
    source_map: &Bound<'py, PyAny>,
    source_load_entries: &Bound<'py, PyAny>,
) -> PyResult<()> {
    let py = project.py();
    let loader_functions = native_field(project, "loader_functions")?;
    let loader_by_name = by_name(&loader_functions)?;
    let selected_names = PyFrozenSet::new(
        py,
        source_load_entries
            .try_iter()?
            .map(|entry| native_field(&entry?, "name"))
            .collect::<PyResult<Vec<_>>>()?,
    )?;
    let existing = native_field(snapshot, "existing_relations")?;
    for entry in source_load_entries.try_iter()? {
        let source_entry = mapping_get(source_map, native_field(&entry?, "name")?)?;
        if source_entry.is_none() || native_field(&source_entry, "loader")?.is_none() {
            continue;
        }
        let Some(loader_function) =
            loader_by_name.get_item(native_field(&source_entry, "loader")?)?
        else {
            continue;
        };
        let dependencies = object(
            py,
            upstream_loader_dependency_names(&loader_function, &loader_functions)?,
        )?;
        for dependency_name in dependencies.try_iter()? {
            let dependency_name = dependency_name?;
            let dependency = mapping_get(source_map, &dependency_name)?;
            if dependency.is_none()
                || selected_names.contains(native_field(&dependency, "name")?)?
            {
                continue;
            }
            let table = native_field(&dependency, "table")?;
            let target = if table.is_truthy()? {
                table
            } else {
                native_field(&dependency, "name")?
            };
            if existing.contains(&target)? {
                continue;
            }
            let source_name = native_field(&source_entry, "name")?.str()?;
            return Err(error_of(
                py,
                ErrorId::PlannerInput,
                &format!(
                    "Source '{source_name}' requires intermediate loader '{}', but its target \
                     relation '{}' does not exist; use +source:{source_name} to refresh upstream \
                     ingress dependencies",
                    dependency_name.str()?,
                    target.str()?,
                ),
                &[],
            ));
        }
    }
    Ok(())
}

/// Build one canonical function entry from resolved relation inputs.
pub(crate) fn function_entry<'py>(
    function: &Bound<'py, PyAny>,
    dialect: &Bound<'py, Dialect>,
    relations: &Bound<'py, PyAny>,
    (fingerprint_query_sql, previous_query_sql, reason): (
        Bound<'py, PyAny>,
        Bound<'py, PyAny>,
        Bound<'py, PyAny>,
    ),
) -> PyResult<Bound<'py, PyAny>> {
    let py = function.py();
    let body_sql = resolve_function_sql(
        (&dialect.clone().into_any(), function),
        (
            &native_field(relations, "model_locations")?,
            &native_field(relations, "seed_locations")?,
            &native_field(relations, "function_locations")?,
        ),
        (
            &native_field(relations, "source_read_map")?,
            &native_field(relations, "source_warehouse_columns")?,
            &native_field(relations, "star_exclude_keyword")?,
        ),
    )?;
    planner_model(
        py,
        RecordId::FunctionPlanEntry,
        &[
            ("key", sqlbuild_python_project::resource_views::main::function_reads::key::key(function)?),
            ("name", sqlbuild_python_project::resource_views::main::function_reads::name::name(function)?),
            ("relative_path", relative_path(function)?),
            ("destination", sqlbuild_python_project::resource_views::main::function_reads::destination::destination(function)?),
            ("arguments", arguments(function)?),
            ("returns", returns(function)?),
            ("body_sql", body_sql),
            ("fingerprint_query_sql", fingerprint_query_sql),
            (
                "fingerprint_destination",
                fingerprint_destination(function)?,
            ),
            ("return_columns", return_columns(function)?),
            ("language", language(function)?),
            (
                "source_file_path",
                source_file_path(function)?,
            ),
            (
                "runtime_version",
                runtime_version(function)?,
            ),
            ("entry_point", entry_point(function)?),
            ("packages", packages(function)?),
            ("dataframe", dataframe(function)?),
            ("previous_query_sql", previous_query_sql),
            ("reason", reason),
        ],
    )
}

fn function_entries<'py>(
    (project, dialect, snapshot): (&Bound<'py, PyAny>, &Bound<'py, Dialect>, &Bound<'py, PyAny>),
    relations: &Bound<'py, PyAny>,
    changes: &Bound<'py, PyAny>,
    selected_keys: &Bound<'py, PyAny>,
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    let py = project.py();
    let functions = native_field(changes, "functions")?;
    let previous = native_field(&native_field(snapshot, "fingerprints")?, "functions")?;
    let mut entries: Vec<Bound<'py, PyAny>> = Vec::new();
    for function in
        sqlbuild_python_project::compiled_views::main::project::functions::functions(project)?
            .try_iter()?
    {
        let function = function?;
        if !selected_keys.contains(
            sqlbuild_python_project::resource_views::main::function_reads::key::key(&function)?,
        )? {
            continue;
        }
        let name =
            sqlbuild_python_project::resource_views::main::function_reads::name::name(&function)?;
        let change = functions.get_item(&name)?;
        let previous_query_sql = if previous.contains(&name)? {
            native_field(&previous.get_item(&name)?, "definition")?
        } else {
            none(py)
        };
        entries.push(function_entry(
            &function,
            dialect,
            relations,
            (
                native_field(&change, "fingerprint_sql")?,
                previous_query_sql,
                native_field(&change, "reason")?,
            ),
        )?);
    }
    Ok(entries)
}

/// Whether a test is named by the selection or covers a selected resource, and not excluded.
pub(crate) fn test_selected(
    test: &Bound<'_, PyAny>,
    selected_keys: &Bound<'_, PyAny>,
    selection: &Bound<'_, PyAny>,
) -> PyResult<bool> {
    let parent = native_field(test, "parent_name")?;
    let name = if parent.is_truthy()? {
        parent
    } else {
        native_field(test, "name")?
    };
    if native_field(selection, "excluded_names")?.contains(&name)? {
        return Ok(false);
    }
    Ok(native_field(selection, "names")?.contains(&name)?
        || scope_overlaps(&native_field(test, "scope_deps")?, selected_keys)?)
}

/// Planned SQL test entries and the warnings planning them produced.
pub(crate) struct SelectedTests<'py> {
    pub(super) entries: Vec<Bound<'py, PyAny>>,
    pub(super) warnings: Vec<Bound<'py, PyAny>>,
}

/// Selected SQL test entries and their warnings, failing on invalid fixtures.
pub(crate) fn selected_test_entries<'py>(
    (project, dialect): (&Bound<'py, PyAny>, &Bound<'py, Dialect>),
    selected_keys: &Bound<'py, PyAny>,
    selection: &Bound<'py, PyAny>,
    case_name: &Bound<'py, PyAny>,
) -> PyResult<SelectedTests<'py>> {
    let py = project.py();
    let mut selected: Vec<Bound<'py, PyAny>> = Vec::new();
    for test in sql_tests(project)?.try_iter()? {
        let test = test?;
        if !test_selected(&test, selected_keys, selection)? {
            continue;
        }
        if !case_name.is_none() && native_field(&test, "case_name")?.ne(case_name)? {
            continue;
        }
        selected.push(test);
    }
    if selected.is_empty() {
        return Ok(SelectedTests {
            entries: Vec::new(),
            warnings: Vec::new(),
        });
    }
    let results = test_plan_results((project, dialect), &selected)?;
    selected_from_results(py, results.try_iter()?.collect::<PyResult<Vec<_>>>()?)
}

/// The planned entries of the tests in `names`, by own or parent name, within `case_name`.
pub(crate) fn named_test_entries<'py>(
    (project, dialect): (&Bound<'py, PyAny>, &Bound<'py, Dialect>),
    names: &HashSet<String>,
    case_name: &Bound<'py, PyAny>,
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    let mut named: Vec<Bound<'py, PyAny>> = Vec::new();
    for test in sql_tests(project)?.try_iter()? {
        let test = test?;
        if !case_name.is_none() && native_field(&test, "case_name")?.ne(case_name)? {
            continue;
        }
        let parent = native_field(&test, "parent_name")?;
        let name: String = if parent.is_truthy()? {
            parent.extract()?
        } else {
            native_field(&test, "name")?.extract()?
        };
        if names.contains(&name) {
            named.push(test);
        }
    }
    if named.is_empty() {
        return Ok(Vec::new());
    }
    let results = test_plan_results((project, dialect), &named)?;
    Ok(selected_from_results(
        project.py(),
        results.try_iter()?.collect::<PyResult<Vec<_>>>()?,
    )?
    .entries)
}

/// One plan result per test in `tests`, in order, with fixture diagnostics in place of failed plans.
fn test_plan_results<'py>(
    (project, dialect): (&Bound<'py, PyAny>, &Bound<'py, Dialect>),
    tests: &[Bound<'py, PyAny>],
) -> PyResult<Bound<'py, PyTuple>> {
    let py = project.py();
    let analysis = native_field(&native_field(project, "settings")?, "sql_analysis")?;
    let fixture_context = if analysis.is_truthy()? {
        Bound::new(py, planning_context(project, None)?)?.into_any()
    } else {
        none(py)
    };
    assemble_sql_test_plans(
        tests,
        (project, dialect),
        &SqlTestAssembly {
            sql_analysis_enabled: analysis,
            validate_fixtures: true,
            fixture_planning_context: fixture_context,
        },
    )
}

/// The entries and warnings of planned results, failing on invalid fixtures.
fn selected_from_results<'py>(
    py: Python<'py>,
    results: Vec<Bound<'py, PyAny>>,
) -> PyResult<SelectedTests<'py>> {
    let mut entries: Vec<Bound<'py, PyAny>> = Vec::new();
    let mut warnings: Vec<Bound<'py, PyAny>> = Vec::new();
    let mut diagnostics: Vec<String> = Vec::new();
    for result in results {
        let entry = native_field(&result, "entry")?;
        if entry.is_none() {
            for diagnostic in native_field(&result, "fixture_diagnostics")?.try_iter()? {
                diagnostics.push(diagnostic?.str()?.to_string());
            }
            continue;
        }
        entries.push(entry);
        for warning in native_field(&result, "warnings")?.try_iter()? {
            warnings.push(warning?);
        }
    }
    if !diagnostics.is_empty() {
        return Err(error_of(
            py,
            ErrorId::PlannerInput,
            &format!("Invalid SQL test fixtures:\n- {}", diagnostics.join("\n- ")),
            &[],
        ));
    }
    Ok(SelectedTests { entries, warnings })
}

/// The selection's entries from every test a held project planned once, or `None` to plan it.
fn held_selected_test_entries<'py>(
    (project, dialect): (&Bound<'py, PyAny>, &Bound<'py, Dialect>),
    selected_keys: &Bound<'py, PyAny>,
    selection: &Bound<'py, PyAny>,
) -> PyResult<Option<SelectedTests<'py>>> {
    let py = project.py();
    let held: Py<NativeCompiledProject> = match project.cast::<NativeProjectView>() {
        Ok(view) => view.get().native_project(py),
        Err(_) => match project.cast::<NativeCompiledProject>() {
            Ok(held) => held.clone().unbind(),
            Err(_) => return Ok(None),
        },
    };
    let tests: Vec<Bound<'py, PyAny>> = sql_tests(project)?.try_iter()?.collect::<PyResult<_>>()?;
    let results: Arc<OnceLock<Option<Py<PyTuple>>>> =
        held.bind(py).borrow().held_sql_test_results();
    if results.get().is_none() {
        let planned: Option<Py<PyTuple>> = match test_plan_results((project, dialect), &tests) {
            Ok(planned) => {
                write_console(
                    py,
                    STDERR,
                    &format!(
                        "Planned the publication's {} SQL tests once for previews.\n",
                        tests.len()
                    ),
                )?;
                Some(planned.unbind())
            }
            Err(error) if error.is_instance_of::<PyException>(py) => {
                write_console(
                    py,
                    STDERR,
                    &format!(
                        "Planning the publication's SQL tests once failed, so each preview plans its own: {error}\n"
                    ),
                )?;
                None
            }
            Err(error) => return Err(error),
        };
        drop(results.set(planned));
    }
    let Some(Some(planned)) = results.get() else {
        return Ok(None);
    };
    let planned: &Bound<'py, PyTuple> = planned.bind(py);
    if planned.len() != tests.len() {
        return Ok(None);
    }
    let mut selected: Vec<Bound<'py, PyAny>> = Vec::new();
    for (position, test) in tests.iter().enumerate() {
        if test_selected(test, selected_keys, selection)? {
            selected.push(planned.get_item(position)?);
        }
    }
    selected_from_results(py, selected).map(Some)
}

/// SQL tests selected by name or overlapping one selection; `held` reads a held project's plans.
fn planned_sql_tests<'py>(
    project: &Bound<'py, PyAny>,
    dialect: &Bound<'py, Dialect>,
    (selected_keys, selection): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    held: bool,
) -> PyResult<Bound<'py, PyAny>> {
    let py = project.py();
    let reused: Option<SelectedTests<'py>> = if held {
        held_selected_test_entries((project, dialect), selected_keys, selection)?
    } else {
        None
    };
    let selected = match reused {
        Some(selected) => selected,
        None => selected_test_entries((project, dialect), selected_keys, selection, &none(py))?,
    };
    native(
        py,
        RecordId::PlannedSqlTests,
        &[
            ("selected_keys", selected_keys.clone()),
            ("sql_test_selection", selection.clone()),
            ("entries", tuple_of(py, selected.entries)?),
            ("warnings", tuple_of(py, selected.warnings)?),
        ],
    )
}

/// The names of the planned models whose relation the inspected warehouse already holds.
fn existing_model_names<'py>(
    model_entries: &Bound<'py, PyAny>,
    existing_relations: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let mut names: Vec<Bound<'py, PyAny>> = Vec::new();
    for entry in model_entries.try_iter()? {
        let name = native_field(&entry?, "name")?;
        if existing_relations.contains(&name)? {
            names.push(name);
        }
    }
    Ok(PyFrozenSet::new(model_entries.py(), names)?.into_any())
}

/// The plan output's fields from planned entries and resolved relation inputs.
pub(crate) fn plan_output_fields<'py>(
    inputs: PlanOutputInputs<'py>,
) -> PyResult<Vec<(&'static str, Bound<'py, PyAny>)>> {
    let PlanOutputInputs {
        project,
        dialect,
        scope,
        snapshot,
        relations,
        changes,
        model_entries,
        model_warnings,
        reload_sources,
        extras,
        audits_not_run,
    } = inputs;
    let py = project.py();
    let extras = if extras.is_none() {
        native(py, RecordId::PlanOutputExtras, &[])?
    } else {
        extras
    };
    let selected_keys = native_field(&scope, "selected_keys")?;
    let execution_order = native_field(&scope, "execution_order")?;
    let upstream_deps = native_field(&scope, "upstream_deps")?;
    let downstream_deps = native_field(&scope, "downstream_deps")?;
    let source_map = native_field(&relations, "source_map")?;
    let seeds = seed_entries(&project, &snapshot, &selected_keys, &extras)?;
    let source_load_entries = if native_field(&scope, "load_sources")?.is_truthy()? {
        object(
            py,
            build_source_load_entries(
                &execution_order,
                &selected_keys,
                source_map.cast::<PyDict>()?,
                reload_sources.is_truthy()?,
            )?,
        )?
    } else {
        PyTuple::empty(py).into_any()
    };
    require_intermediate_loader_targets(&project, &snapshot, &source_map, &source_load_entries)?;
    let (load_entries, added_load_keys): PlannedLoads<'py> =
        if native_field(&scope, "load_sources")?.is_truthy()? {
            planned_loads(
                &project,
                &selected_keys,
                &source_map,
                reload_sources.is_truthy()?,
            )?
        } else {
            (Vec::new(), Vec::new())
        };
    let selected_keys: Bound<'py, PyAny> = if added_load_keys.is_empty() {
        selected_keys
    } else {
        let mut keys: Vec<Bound<'py, PyAny>> =
            selected_keys.try_iter()?.collect::<PyResult<_>>()?;
        keys.extend(added_load_keys);
        PyFrozenSet::new(py, keys)?.into_any()
    };
    let functions = function_entries(
        (&project, &dialect, &snapshot),
        &relations,
        &changes,
        &selected_keys,
    )?;
    let connection_functions = connection_function_entries(
        (&project, &dialect),
        (&upstream_deps, &relations, &changes),
        &selected_keys,
    )?;
    let materializations = PyDict::new(py);
    for entry in &model_entries {
        materializations.set_item(
            native_field(entry, "name")?,
            native_field(entry, "materialization_type")?,
        )?;
    }
    let audit_entries = object(
        py,
        build_selected_audit_entries(Some(&keywords(
            py,
            &[
                ("project", project.clone()),
                ("dialect", dialect.clone().into_any()),
                ("scope", scope.clone()),
                ("relations", relations.clone()),
                ("model_materializations", materializations.into_any()),
            ],
        )?))?,
    )?;
    let selection = native_field(&scope, "sql_test_selection")?;
    let mut planned = native_field(&extras, "planned_sql_tests")?;
    if planned.is_none()
        || native_field(&planned, "selected_keys")?.ne(&selected_keys)?
        || native_field(&planned, "sql_test_selection")?.ne(&selection)?
    {
        planned = planned_sql_tests(&project, &dialect, (&selected_keys, &selection), false)?;
    }
    let test_entries = native_field(&planned, "entries")?;
    let mut test_keys: Vec<Bound<'py, PyAny>> = Vec::new();
    for entry in test_entries.try_iter()? {
        test_keys.push(native_field(&entry?, "key")?);
    }
    let scoped_keys = selected_keys.call_method1("__or__", (PyFrozenSet::new(py, test_keys)?,))?;
    let mut scoped_order: Vec<Bound<'py, PyAny>> = Vec::new();
    for key in execution_order.try_iter()? {
        let key = key?;
        if scoped_keys.contains(&key)? {
            scoped_order.push(key);
        }
    }
    let mut warnings: Vec<Bound<'py, PyAny>> = model_warnings;
    for warning in native_field(&planned, "warnings")?.try_iter()? {
        warnings.push(warning?);
    }
    let gates = audit_gates(
        &audit_entries,
        (&scoped_order, &downstream_deps),
        &audits_not_run,
    )?;
    let model_entries = tuple_of(py, model_entries)?;
    let run_hooks = native_field(&project, "run_hooks")?.cast_into::<PyDict>()?;
    let (resolved, failed) = (PyDict::new(py), PyDict::new(py));
    if !run_hooks.is_empty() {
        let syntax = native_field(&project, "sql_lexical_syntax")?;
        let resolution = Resolution {
            dialect: dialect.clone(),
            external: py.None().into_bound(py),
            source_map: native_field(&relations, "source_read_map")?,
            source_warehouse_columns: native_field(&relations, "source_warehouse_columns")?,
            model_locations: native_field(&relations, "model_locations")?,
            seed_locations: native_field(&relations, "seed_locations")?,
            function_locations: native_field(&relations, "function_locations")?,
        };
        for (phase, hooks) in run_hooks.iter() {
            if hooks.is_empty()? {
                continue;
            }
            let hooks = resolution.hook(hooks, &format!("hooks.{phase}"))?;
            resolved.set_item(&phase, with_run_status(&hooks, (&dialect, &syntax), false)?)?;
            failed.set_item(&phase, with_run_status(&hooks, (&dialect, &syntax), true)?)?;
        }
    }
    Ok(vec![
        ("run_hooks", resolved.into_any()),
        ("failed_run_hooks", failed.into_any()),
        ("execution_order", tuple_of(py, scoped_order)?),
        ("model_entries", model_entries.clone()),
        ("seed_entries", tuple_of(py, seeds)?),
        (
            "source_load_entries",
            PyTuple::new(
                py,
                source_load_entries
                    .try_iter()?
                    .collect::<PyResult<Vec<_>>>()?,
            )?
            .into_any(),
        ),
        ("load_entries", tuple_of(py, load_entries)?),
        ("function_entries", tuple_of(py, functions)?),
        ("connection_functions", tuple_of(py, connection_functions)?),
        (
            "audit_entries",
            PyTuple::new(py, audit_entries.try_iter()?.collect::<PyResult<Vec<_>>>()?)?.into_any(),
        ),
        (
            "test_entries",
            PyTuple::new(py, test_entries.try_iter()?.collect::<PyResult<Vec<_>>>()?)?.into_any(),
        ),
        ("selected_keys", selected_keys),
        ("warnings", tuple_of(py, warnings)?),
        (
            "existing_model_names",
            existing_model_names(
                &model_entries,
                &native_field(&snapshot, "existing_relations")?,
            )?,
        ),
        (
            "end_audit_source_keys",
            native_field(&scope, "end_audit_source_keys")?,
        ),
        ("selected_audit_names", selected_audit_names(&scope)?),
        (
            "audits_not_run",
            pyo3::IntoPyObject::into_pyobject(audits_not_run, py)?.into_any(),
        ),
        ("audit_gates", gates.into_any()),
        ("upstream_deps", upstream_deps),
        ("downstream_deps", downstream_deps),
        (
            "model_locations",
            native_field(&relations, "model_locations")?,
        ),
        (
            "seed_locations",
            native_field(&relations, "seed_locations")?,
        ),
        (
            "function_locations",
            native_field(&relations, "function_locations")?,
        ),
        ("source_map", source_map),
        (
            "source_read_map",
            native_field(&relations, "source_read_map")?,
        ),
        (
            "python_source_read_map",
            native_field(&relations, "python_source_read_map")?,
        ),
        ("hook_functions", native_field(&project, "hook_functions")?),
        (
            "enforce_explicit_references",
            native_field(&project, "enforce_explicit_references")?,
        ),
        (
            "provider_usages",
            plan_provider_usages(&project, &model_entries, &source_load_entries)?,
        ),
        (
            "python_identity_fingerprints",
            native_field(&native_field(&snapshot, "fingerprints")?, "python_nodes")?,
        ),
        (
            "recorded_fingerprints",
            native_field(&snapshot, "fingerprints")?,
        ),
    ])
}

/// The audits the scope selects by name, sorted.
fn selected_audit_names<'py>(scope: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let mut names: Vec<String> = scope_data(scope)?.audits.iter().cloned().collect();
    names.sort();
    Ok(PyTuple::new(scope.py(), names)?.into_any())
}

/// Plan SQL tests selected by name or overlapping one selection into a reusable result.
pub(crate) fn plan_selected_sql_tests<'py>(
    project: &Bound<'py, PyAny>,
    dialect: &Bound<'py, Dialect>,
    (selected_keys, sql_test_selection): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    held: bool,
) -> PyResult<Bound<'py, PyAny>> {
    planned_sql_tests(project, dialect, (selected_keys, sql_test_selection), held)
}

/// Selected SQL test entries and warnings, optionally narrowed to one parameterized case.
#[pyfunction]
#[pyo3(signature = (**kwargs))]
pub(crate) fn build_selected_test_entries<'py>(
    py: Python<'py>,
    kwargs: Option<Bound<'py, PyDict>>,
) -> PyResult<(Bound<'py, PyList>, Bound<'py, PyList>)> {
    let args = KeywordArguments::read(
        py,
        "build_selected_test_entries",
        kwargs,
        (
            &["project", "dialect", "selected_keys", "sql_test_selection"],
            &["case_name"],
        ),
    )?;
    let selected = selected_test_entries(
        (
            &args.value("project")?,
            &Dialect::passed(args.value("dialect")?)?,
        ),
        &args.value("selected_keys")?,
        &args.value("sql_test_selection")?,
        &args.value("case_name")?,
    )?;
    Ok((
        PyList::new(py, selected.entries)?,
        PyList::new(py, selected.warnings)?,
    ))
}
