//! The text plan: planner objects read by attribute into the native plan report.

use std::collections::BTreeSet;

use crate::plan_output::_helpers::window_use::window_use;
use crate::plan_output::main::cursor_bound_display::cursor_bound_display;
use crate::plan_output::main::inclusive_cursor_end::inclusive_cursor_end;
use crate::plan_output::main::items::items;
use crate::plan_output::main::text::text;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyModule, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods, PyList, PyString, PyTuple};
use sqlbuild_analysis::node_set_dependencies::main::wait_changes::wait_changes;
use sqlbuild_core::cli_text::models::{
    CliStyle, CursorPlanText, DisplayLimit, FunctionPlanText, LoadPlanText, ModelPlanText,
    PlanTextReport, PlanWarningText, ProviderUsageText, PythonPlanText, RenameHintText,
    SchemaFindingText, SeedPlanText, SourceFreshnessText, SourceLoadPlanText,
};
use sqlbuild_core::plan_display::main::format_query_diff::format_query_diff;

use crate::plan_output::_helpers::cursor_details::CursorDetails;
use crate::plan_output::_helpers::cursor_details::DEFERRED;
use crate::plan_output::_helpers::cursor_details::RESOLVED;
use crate::plan_output::_helpers::cursor_details::cursor_details;
use crate::plan_output::_helpers::cursor_details::runtime_inputs_clause;
use crate::plan_output::_helpers::display::format_no_input_rows;
use crate::plan_output::_helpers::display::format_waiting_on_empty_inputs;
use crate::plan_output::_helpers::display::model_materialization_label;
use crate::plan_output::_helpers::migrations::pre_build_lines;
use crate::plan_output::_helpers::plan_json::unified_diff;
use crate::plan_output::_helpers::plan_json::{ERROR_ACTION, PLANNING_ERROR_REASON};
use crate::plan_output::_helpers::python_identity::changed_modules;
use crate::plan_output::_helpers::python_identity::definition_source_text;
use crate::plan_output::_helpers::python_identity::dependency_source_text;
use crate::plan_output::_helpers::values::optional_text;
use crate::plan_output::_helpers::values::texts;
use crate::plan_output::main::format_plan::format_plan;
use crate::plan_output::models::PlanTextFlags;
use sqlbuild_python_base::boundary::models::KeywordArguments;
use sqlbuild_python_base::python_entry;
use sqlbuild_python_base::records::main::construct::new_record::new_record;
use sqlbuild_python_base::records::main::construct::record_class::record_class;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::mapping_get::mapping_get;
use sqlbuild_python_base::records::types::RecordId;
use sqlbuild_python_front::cursor::main::scalars::sentinel_to_token::sentinel_to_token;
use sqlbuild_python_project::compiled_project::constants::{
    BUILD_FUNCTIONS_SOURCES_KEY, JOB_IGNORED_AUDIT_FAILURES_KEY, JOB_WAREHOUSES_KEY,
    MODEL_WAREHOUSES_KEY, RUN_TESTS_SOURCES_KEY,
};
use sqlbuild_python_project::compiled_project::main::named_warehouses::named_warehouses;

const SKIP_ACTION: &str = "skip";
const QUERY_CHANGED: &str = "query_changed";
const CONFIG_CHANGED: &str = "config_changed";
const MICROBATCH_MODE: &str = "microbatch";
const ERROR_SEVERITY: &str = "error";
const CREATE_TABLE_ACTION: &str = "create_table";
/// An unbounded end of a full build's cursor range.
const UNBOUNDED_RANGE_END: &str = "(unbounded)";
const CHANGED_IDENTITY: &str = "changed";
pub(crate) const PLAN_OPTIONS: (&[&str], &[&str]) = (
    &["plan"],
    &[
        "full_refresh",
        "use_color",
        "include_header",
        "display_options",
        "python_plan_entries",
        "include_direct_freshness_diagnostics",
        "include_completion",
        "changed_sections",
    ],
);

/// The coloured unified diff between a previous and a current query.
pub(crate) fn query_diff(
    previous: &Bound<'_, PyAny>,
    current: &Bound<'_, PyAny>,
) -> PyResult<Vec<String>> {
    let lines = unified_diff(
        previous.py(),
        &previous.extract::<String>()?,
        &current.extract::<String>()?,
    )?;
    Ok(format_query_diff(&lines, CliStyle { use_color: true }))
}

fn token<'py>(bound: Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    Ok(PyString::new(bound.py(), &sentinel_to_token(&bound)?).into_any())
}

/// `start → inclusive end` of resolved bounds, in the model's cursor display.
fn cursor_range(entry: &Bound<'_, PyAny>, bounds: &Bound<'_, PyAny>) -> PyResult<String> {
    let (cursor_type, cursor_grain) = (
        native_field(entry, "cursor_type")?,
        native_field(entry, "cursor_grain")?,
    );
    let start: String = cursor_bound_display(
        &token(native_field(bounds, "start")?)?,
        &cursor_type,
        &cursor_grain,
    )?;
    let end: String = inclusive_cursor_end(
        &token(native_field(bounds, "end")?)?,
        &cursor_type,
        &cursor_grain,
    )?;
    Ok(format!("{start} \u{2192} {end}"))
}

/// A non-microbatch full build's range: its `cursor_start` floor, or unbounded, to unbounded; `None` for other builds.
fn full_build_range(entry: &Bound<'_, PyAny>, runtime_owned: bool) -> PyResult<Option<String>> {
    if runtime_owned
        || native_field(entry, "incremental_mode")?.eq(MICROBATCH_MODE)?
        || !native_field(&native_field(entry, "action")?, "value")?.eq(CREATE_TABLE_ACTION)?
    {
        return Ok(None);
    }
    let start: String = optional_text(&native_field(entry, "cursor_start")?)?
        .unwrap_or_else(|| UNBOUNDED_RANGE_END.to_owned());
    Ok(Some(format!("{start} \u{2192} {UNBOUNDED_RANGE_END}")))
}

fn cursor_text(entry: &Bound<'_, PyAny>, details: CursorDetails<'_>) -> PyResult<CursorPlanText> {
    let empty_inputs_window: Option<String> = if details.empty_inputs.is_truthy()? {
        Some(if details.waiting_on_empty_inputs {
            format_waiting_on_empty_inputs(&details.empty_inputs)?
        } else {
            format_no_input_rows(&details.empty_inputs)?
        })
    } else {
        None
    };
    let range: Option<String> = match &details.resolved_bounds {
        Some(bounds) => Some(cursor_range(entry, bounds)?),
        None => full_build_range(entry, details.runtime_owned)?,
    };
    Ok(CursorPlanText {
        column: optional_text(&native_field(entry, "cursor_column")?)?.unwrap_or_default(),
        cursor_type: optional_text(&native_field(entry, "cursor_type")?)?,
        microbatch: native_field(entry, "incremental_mode")?.eq(MICROBATCH_MODE)?,
        requested_start: details.requested_start,
        requested_end: details.requested_end,
        empty_inputs_window,
        waiting_on_empty_inputs: details.waiting_on_empty_inputs,
        range,
        declared_grain: details.declared_grain,
        effective_grain: details.effective_grain,
        declared_batch_size: details.declared_batch_size,
        effective_batch_size: details.effective_batch_size,
        planned_batch_count: details.planned_batch_count,
        runtime_owned: details.runtime_owned,
        resolved: details.resolution_status == RESOLVED,
        deferred: details.resolution_status == DEFERRED,
        runtime_inputs_clause: runtime_inputs_clause(entry)?,
        batch_concurrency: text(&native_field(entry, "batch_concurrency")?)?,
        unaccounted_partition_policy: optional_text(&native_field(
            entry,
            "unaccounted_partition_policy",
        )?)?,
    })
}

/// `json.dumps(json.loads(metadata).get("config", {}), sort_keys=True, indent=2, default=str)`.
fn config_json<'py>(metadata_json: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'_> = metadata_json.py();
    let json: Bound<'_, PyModule> = py.import("json")?;
    let payload: Bound<'_, PyAny> = match json.call_method1("loads", (metadata_json,)) {
        Ok(payload) => payload,
        Err(error) if error.is_instance(py, &native_field(&json, "JSONDecodeError")?) => {
            return Ok(metadata_json.clone());
        }
        Err(error) => return Err(error),
    };
    let config: Bound<'_, PyAny> = match payload.cast::<PyDict>() {
        Ok(payload) => payload
            .get_item("config")?
            .unwrap_or_else(|| PyDict::new(py).into_any()),
        Err(_) => PyDict::new(py).into_any(),
    };
    let keywords: Bound<'_, PyDict> = PyDict::new(py);
    keywords.set_item("sort_keys", true)?;
    keywords.set_item("indent", 2)?;
    keywords.set_item("default", py.import("builtins")?.getattr("str")?)?;
    native_field(&json, "dumps")?.call((config,), Some(&keywords))
}

/// The plain unified diff of a model's config since its last build, when its config changed.
pub(crate) fn model_config_diff(
    entry: &Bound<'_, PyAny>,
    reason: &str,
) -> PyResult<Option<Vec<String>>> {
    if !native_field(entry, "config_changed")?.is_truthy()? && reason != CONFIG_CHANGED {
        return Ok(None);
    }
    let (previous, current) = (
        native_field(entry, "previous_metadata_json")?,
        native_field(entry, "fingerprint_metadata_json")?,
    );
    if previous.is_none() || current.is_none() {
        return Ok(None);
    }
    let (previous, current) = (config_json(&previous)?, config_json(&current)?);
    if previous.eq(&current)? {
        return Ok(None);
    }
    unified_diff(
        entry.py(),
        &previous.extract::<String>()?,
        &current.extract::<String>()?,
    )
    .map(Some)
}

/// The plain unified diff of a changed model's query since its last build, when that query is known.
pub(crate) fn model_query_diff(
    entry: &Bound<'_, PyAny>,
    reason: &str,
) -> PyResult<Option<Vec<String>>> {
    let previous: Bound<'_, PyAny> = native_field(entry, "previous_query_sql")?;
    if previous.is_none()
        || (!native_field(entry, "query_changed")?.is_truthy()? && reason != QUERY_CHANGED)
    {
        return Ok(None);
    }
    unified_diff(
        entry.py(),
        &previous.extract::<String>()?,
        &native_field(entry, "fingerprint_query_sql")?.extract::<String>()?,
    )
    .map(Some)
}

fn coloured(diff: Option<Vec<String>>) -> Option<Vec<String>> {
    diff.map(|lines| format_query_diff(&lines, CliStyle { use_color: true }))
}

/// A model's planning error as `sqb` prints errors: `error[CODE]: message`, then its help.
fn planning_error_text(warning: &Bound<'_, PyAny>) -> PyResult<PlanWarningText> {
    let message: String = text(&native_field(warning, "message")?)?;
    let code: Option<String> = optional_text(&native_field(warning, "code")?)?;
    let help: Option<String> = optional_text(&native_field(warning, "help")?)?;
    let mut lines: String = match code {
        Some(code) => format!("error[{code}]: {message}"),
        None => message,
    };
    if let Some(help) = help {
        lines.push_str(&format!("\nhelp: {help}"));
    }
    Ok(PlanWarningText {
        severity: ERROR_SEVERITY.to_owned(),
        message: lines,
        model_name: optional_text(&native_field(warning, "model_name")?)?,
        code: None,
    })
}

fn model_text(entry: &Bound<'_, PyAny>) -> PyResult<ModelPlanText> {
    let action: String = text(&native_field(&native_field(entry, "action")?, "value")?)?;
    let reason: String = text(&native_field(&native_field(entry, "reason")?, "value")?)?;
    let name: String = text(&native_field(entry, "name")?)?;
    if !native_field(entry, "planning_error")?.is_none() {
        return Ok(ModelPlanText {
            name,
            action: ERROR_ACTION.to_owned(),
            reason: PLANNING_ERROR_REASON.to_owned(),
            ..ModelPlanText::default()
        });
    }
    if action == SKIP_ACTION {
        return Ok(ModelPlanText {
            name,
            action,
            reason,
            skip_reason: optional_text(&native_field(entry, "skip_reason")?)?,
            ..ModelPlanText::default()
        });
    }
    let backfill: Bound<'_, PyAny> = native_field(entry, "backfill")?;
    let mut schema_findings: Vec<SchemaFindingText> = Vec::new();
    for finding in items(&native_field(entry, "schema_findings")?)? {
        schema_findings.push(SchemaFindingText {
            kind: text(&native_field(&native_field(&finding, "kind")?, "value")?)?,
            column_name: text(&native_field(&finding, "column_name")?)?,
            expected_type: optional_text(&native_field(&finding, "expected_type")?)?,
            actual_type: optional_text(&native_field(&finding, "actual_type")?)?,
        });
    }
    let mut rename_hints: Vec<RenameHintText> = Vec::new();
    for hint in items(&native_field(entry, "column_rename_hints")?)? {
        rename_hints.push(RenameHintText {
            added_column: text(&native_field(&hint, "added_column")?)?,
            message: text(&native_field(&hint, "message")?)?,
        });
    }
    Ok(ModelPlanText {
        materialization_label: model_materialization_label(entry)?,
        custom_materialization_name: optional_text(&native_field(
            entry,
            "custom_materialization_name",
        )?)?,
        backfill_action: text(&native_field(&native_field(&backfill, "action")?, "value")?)?,
        backfill_duration: optional_text(&native_field(&backfill, "duration")?)?,
        cursor: cursor_details(entry)?
            .map(|details| cursor_text(entry, details))
            .transpose()?,
        changed_functions: texts(&native_field(entry, "changed_functions")?)?,
        schema_findings,
        rename_hints,
        config_diff: coloured(model_config_diff(entry, &reason)?),
        query_diff: coloured(model_query_diff(entry, &reason)?),
        reinitialised_by: optional_text(&native_field(entry, "reinitialised_by")?)?,
        paused: native_field(entry, "dynamic_paused")?.is_truthy()?,
        skip_reason: None,
        name,
        action,
        reason,
    })
}

fn function_text(entry: &Bound<'_, PyAny>) -> PyResult<FunctionPlanText> {
    let reason: String = text(&native_field(&native_field(entry, "reason")?, "value")?)?;
    let previous: Bound<'_, PyAny> = native_field(entry, "previous_query_sql")?;
    let query_diff_lines: Option<Vec<String>> = if reason == QUERY_CHANGED && !previous.is_none() {
        Some(query_diff(
            &previous,
            &native_field(entry, "fingerprint_query_sql")?,
        )?)
    } else {
        None
    };
    Ok(FunctionPlanText {
        name: text(&native_field(entry, "name")?)?,
        kind: if native_field(entry, "return_columns")?.is_truthy()? {
            "table function".to_owned()
        } else {
            format!(
                "{} udf",
                text(&native_field(&native_field(entry, "language")?, "value")?)?
            )
        },
        reason,
        query_diff: query_diff_lines,
    })
}

fn source_load_text(
    entry: &Bound<'_, PyAny>,
    unbounded: &BTreeSet<String>,
) -> PyResult<SourceLoadPlanText> {
    let strategy: Bound<'_, PyAny> = native_field(entry, "write_strategy")?;
    let loader: Option<String> = native_field(entry, "loader")?.extract()?;
    Ok(SourceLoadPlanText {
        name: text(&native_field(entry, "name")?)?,
        resource_kind: text(&native_field(
            &native_field(entry, "resource_kind")?,
            "value",
        )?)?,
        is_reload: native_field(entry, "is_reload")?.is_truthy()?,
        write_strategy: if strategy.is_none() {
            None
        } else {
            Some(text(&native_field(&strategy, "value")?)?)
        },
        cursor_column: optional_text(&native_field(entry, "cursor_column")?)?,
        unique_key: texts(&native_field(entry, "unique_key")?)?,
        unbounded: loader.is_some_and(|loader| unbounded.contains(&loader)),
    })
}

fn load_text(entry: &Bound<'_, PyAny>) -> PyResult<LoadPlanText> {
    Ok(LoadPlanText {
        name: text(&native_field(entry, "name")?)?,
        every_table: native_field(entry, "every_table")?.is_truthy()?,
        sources: texts(&native_field(entry, "sources")?)?,
        is_reload: native_field(entry, "is_reload")?.is_truthy()?,
        lines: texts(&native_field(entry, "plan_lines")?)?,
        ready: native_field(entry, "plan_ready")?.is_truthy()?,
    })
}

/// What a Python entry now also waits on, or no longer, since the build its identity was recorded by.
pub(crate) fn entry_wait_changes(entry: &Bound<'_, PyAny>, name: &str) -> PyResult<Vec<String>> {
    let previous: Option<String> = native_field(entry, "previous_metadata_json")?.extract()?;
    let current: Option<String> = native_field(entry, "current_metadata_json")?.extract()?;
    Ok(wait_changes(name, previous.as_deref(), current.as_deref()))
}

/// Both identity diffs of a changed Python entry, each as `format_query_diff` lines.
fn python_text(entry: &Bound<'_, PyAny>) -> PyResult<PythonPlanText> {
    let identity_status: String = text(&native_field(
        &native_field(entry, "identity_status")?,
        "value",
    )?)?;
    let mut diffs: [Vec<String>; 2] = [Vec::new(), Vec::new()];
    let mut modules: Vec<String> = Vec::new();
    if identity_status == CHANGED_IDENTITY {
        modules = changed_modules(entry)?;
        let sources = [
            (
                definition_source_text(&native_field(entry, "previous_definition_json")?)?,
                definition_source_text(&native_field(entry, "current_definition_json")?)?,
            ),
            (
                dependency_source_text(&native_field(entry, "previous_metadata_json")?)?,
                dependency_source_text(&native_field(entry, "current_metadata_json")?)?,
            ),
        ];
        for (diff, sources) in diffs.iter_mut().zip(sources) {
            if let (Some(previous), Some(current)) = sources
                && previous != current
            {
                let py: Python<'_> = entry.py();
                *diff = query_diff(
                    &pyo3::types::PyString::new(py, &previous).into_any(),
                    &pyo3::types::PyString::new(py, &current).into_any(),
                )?;
            }
        }
    }
    let [source_diff, dependency_diff] = diffs;
    let name: String = text(&native_field(entry, "name")?)?;
    Ok(PythonPlanText {
        wait_changes: entry_wait_changes(entry, &name)?,
        name,
        kind: text(&native_field(&native_field(entry, "kind")?, "value")?)?,
        phase: text(&native_field(&native_field(entry, "phase")?, "value")?)?,
        identity_status,
        source_diff,
        dependency_diff,
        changed_modules: modules,
        skip_reason: native_field(entry, "skip_reason")?.extract()?,
    })
}

fn provider_usages(
    plan: &Bound<'_, PyAny>,
    python_entries: &[Bound<'_, PyAny>],
) -> PyResult<Vec<ProviderUsageText>> {
    let mut usages: Vec<ProviderUsageText> = Vec::new();
    for usage in items(&native_field(plan, "provider_usages")?)? {
        usages.push(ProviderUsageText {
            provider_name: text(&native_field(&usage, "provider_name")?)?,
            consumer_kind: text(&native_field(&usage, "consumer_kind")?)?,
            consumer_name: text(&native_field(&usage, "consumer_name")?)?,
            parameter_name: text(&native_field(&usage, "parameter_name")?)?,
            annotation_class_name: optional_text(&native_field(&usage, "annotation_class_name")?)?,
        });
    }
    for entry in python_entries {
        let (kind, name) = (
            text(&native_field(&native_field(entry, "kind")?, "value")?)?,
            text(&native_field(entry, "name")?)?,
        );
        for usage in items(&native_field(entry, "provider_usages")?)? {
            usages.push(ProviderUsageText {
                provider_name: text(&native_field(&usage, "provider_name")?)?,
                consumer_kind: kind.clone(),
                consumer_name: name.clone(),
                parameter_name: text(&native_field(&usage, "parameter_name")?)?,
                annotation_class_name: optional_text(&native_field(
                    &usage,
                    "annotation_class_name",
                )?)?,
            });
        }
    }
    Ok(usages)
}

/// `str(item)` of a metadata tuple or list, else nothing.
fn metadata_names(value: Option<Bound<'_, PyAny>>) -> PyResult<Vec<String>> {
    match value {
        Some(value) if value.is_instance_of::<PyTuple>() || value.is_instance_of::<PyList>() => {
            texts(&value)
        }
        _ => Ok(Vec::new()),
    }
}

/// The metadata `selection_diagnostics.enabled` flag, when it is a bool.
pub(crate) fn selection_diagnostics(metadata: &Bound<'_, PyAny>) -> PyResult<Option<bool>> {
    let diagnostics: Bound<'_, PyAny> = mapping_get(metadata, "selection_diagnostics")?;
    let Ok(diagnostics) = diagnostics.cast::<PyDict>() else {
        return Ok(None);
    };
    match diagnostics.get_item("enabled")? {
        Some(enabled) if enabled.is_instance_of::<pyo3::types::PyBool>() => {
            Ok(Some(enabled.is_truthy()?))
        }
        _ => Ok(None),
    }
}

fn source_freshness(metadata: &Bound<'_, PyAny>) -> PyResult<Option<SourceFreshnessText>> {
    let freshness: Bound<'_, PyAny> = mapping_get(metadata, "direct_source_freshness")?;
    let Ok(freshness) = freshness.cast::<PyDict>() else {
        return Ok(None);
    };
    let names = |key: &str| -> PyResult<Vec<String>> { metadata_names(freshness.get_item(key)?) };
    Ok(Some(SourceFreshnessText {
        observed: names("observed_source_names")?,
        changed: names("changed_source_names")?,
        unchanged: names("unchanged_source_names")?,
        unknown: names("unknown_source_names")?,
        age_warnings: names("age_warning_source_names")?,
        age_errors: names("age_error_source_names")?,
        stale_models: names("stale_model_names")?,
        blocked_models: names("blocked_model_names")?,
    }))
}

/// Each source that decided a build switch, such as `run_tests`, with its value; empty when none did.
fn switch_sources(metadata: &Bound<'_, PyAny>, key: &str) -> PyResult<Vec<(String, bool)>> {
    Ok(mapping_get(metadata, key)?
        .extract::<Option<std::collections::BTreeMap<String, bool>>>()?
        .unwrap_or_default()
        .into_iter()
        .collect())
}

/// The names of a metadata tuple that are strings.
fn pruned_models(metadata: &Bound<'_, PyAny>) -> PyResult<Vec<String>> {
    let names: Bound<'_, PyAny> = mapping_get(metadata, "direct_pruned_model_names")?;
    if !names.is_instance_of::<PyTuple>() {
        return Ok(Vec::new());
    }
    let mut kept: Vec<String> = Vec::new();
    for name in items(&names)? {
        if name.is_instance_of::<pyo3::types::PyString>() {
            kept.push(name.extract()?);
        }
    }
    Ok(kept)
}

pub(crate) fn display_limit(options: &Bound<'_, PyAny>) -> PyResult<DisplayLimit> {
    Ok(DisplayLimit {
        max_entries: native_field(options, "max_entries_per_section")?.extract()?,
        overflow_flag: text(&native_field(options, "overflow_flag")?)?,
    })
}

pub(crate) fn report(
    plan: &Bound<'_, PyAny>,
    (display_options, python_plan_entries): (Option<Bound<'_, PyAny>>, Option<Bound<'_, PyAny>>),
    options: &PlanTextFlags,
) -> PyResult<PlanTextReport> {
    let py: Python<'_> = plan.py();
    let display_options: Bound<'_, PyAny> = match display_options {
        Some(given) if !given.is_none() => given,
        _ => new_record(py, RecordId::DisplayOptions, (), None)?,
    };
    let python_entries: Vec<Bound<'_, PyAny>> = match &python_plan_entries {
        Some(entries) => items(entries)?,
        None => Vec::new(),
    };
    let metadata: Bound<'_, PyAny> = native_field(plan, "metadata")?;
    let unbounded: BTreeSet<String> = window_use(plan)?.unzip().0.unwrap_or_default();
    let mut warnings: Vec<PlanWarningText> = Vec::new();
    let mut planning_errors: Vec<Bound<'_, PyAny>> = Vec::new();
    for entry in items(&native_field(plan, "model_entries")?)? {
        let planning_error: Bound<'_, PyAny> = native_field(&entry, "planning_error")?;
        if !planning_error.is_none() {
            planning_errors.push(planning_error);
        }
    }
    for warning in items(&native_field(plan, "warnings")?)? {
        if planning_errors.iter().any(|error| error.is(&warning)) {
            warnings.push(planning_error_text(&warning)?);
            continue;
        }
        warnings.push(PlanWarningText {
            severity: text(&native_field(
                &native_field(&warning, "severity")?,
                "value",
            )?)?,
            message: text(&native_field(&warning, "message")?)?,
            model_name: optional_text(&native_field(&warning, "model_name")?)?,
            code: optional_text(&native_field(&warning, "code")?)?,
        });
    }
    for entries in ["source_load_entries", "load_entries"] {
        for entry in items(&native_field(plan, entries)?)? {
            let refusal: Bound<'_, PyAny> = native_field(&entry, "privilege_refusal")?;
            if !refusal.is_none() {
                warnings.push(planning_error_text(&refusal)?);
            }
        }
    }
    let mut seeds: Vec<SeedPlanText> = Vec::new();
    for seed in items(&native_field(plan, "seed_entries")?)? {
        seeds.push(SeedPlanText {
            name: text(&native_field(&seed, "name")?)?,
            reason: text(&native_field(&seed, "reason")?)?,
        });
    }
    let pre_build: Vec<String> = pre_build_lines(Vec::new(), plan, &display_options)?;
    Ok(PlanTextReport {
        use_color: options.use_color,
        include_header: options.include_header,
        full_refresh: options.full_refresh,
        display: display_limit(&display_options)?,
        include_freshness_diagnostics: options.include_direct_freshness_diagnostics,
        selection_diagnostics: selection_diagnostics(&metadata)?,
        models: items(&native_field(plan, "model_entries")?)?
            .iter()
            .map(model_text)
            .collect::<PyResult<_>>()?,
        functions: items(&native_field(plan, "function_entries")?)?
            .iter()
            .map(function_text)
            .collect::<PyResult<_>>()?,
        seeds,
        source_loads: items(&native_field(plan, "source_load_entries")?)?
            .iter()
            .map(|entry| source_load_text(entry, &unbounded))
            .collect::<PyResult<_>>()?,
        loads: items(&native_field(plan, "load_entries")?)?
            .iter()
            .map(load_text)
            .collect::<PyResult<_>>()?,
        provider_usages: provider_usages(plan, &python_entries)?,
        python_entries: python_entries
            .iter()
            .map(python_text)
            .collect::<PyResult<_>>()?,
        warnings,
        source_freshness: source_freshness(&metadata)?,
        remaining_stale_models: metadata_names(Some(mapping_get(
            &metadata,
            "direct_remaining_stale_model_names",
        )?))?,
        pruned_models: pruned_models(&metadata)?,
        pre_build_lines: pre_build,
        ignore_audit_failures: native_field(plan, "ignore_audit_failures")?.is_truthy()?,
        ignore_audit_failure_jobs: metadata_names(Some(mapping_get(
            &metadata,
            JOB_IGNORED_AUDIT_FAILURES_KEY,
        )?))?,
        run_tests_sources: switch_sources(&metadata, RUN_TESTS_SOURCES_KEY)?,
        build_functions_sources: switch_sources(&metadata, BUILD_FUNCTIONS_SOURCES_KEY)?,
        job_warehouses: named_warehouses(&metadata, JOB_WAREHOUSES_KEY)?,
        model_warehouses: named_warehouses(&metadata, MODEL_WAREHOUSES_KEY)?,
        audits: native_field(plan, "selected_audit_names")?.extract()?,
        audits_not_run: audits_not_run(plan)?,
        audit_gates: audit_gates(plan)?,
        connection_functions: connection_function_names(plan)?,
        run_hooks: run_hook_labels(plan)?,
    })
}

/// The plan's end-of-build audits that won't run, sorted by name, each with its missing reads.
pub(crate) fn audits_not_run(plan: &Bound<'_, PyAny>) -> PyResult<Vec<(String, Vec<String>)>> {
    let mut not_run: Vec<(String, Vec<String>)> = native_field(plan, "audits_not_run")?
        .extract::<std::collections::HashMap<String, Vec<String>>>()?
        .into_iter()
        .collect();
    not_run.sort();
    Ok(not_run)
}

/// The plan's gating end-of-build audits whose failures count, sorted by name, each with the names of the models it holds back in build order.
pub(crate) fn audit_gates(plan: &Bound<'_, PyAny>) -> PyResult<Vec<(String, Vec<String>)>> {
    let mut ignored: Vec<String> = Vec::new();
    for entry in native_field(plan, "audit_entries")?.try_iter()? {
        let entry: Bound<'_, PyAny> = entry?;
        if native_field(&entry, "ignore_failure")?.is_truthy()? {
            ignored.push(native_field(&entry, "name")?.extract()?);
        }
    }
    let mut gates: Vec<(String, Vec<String>)> = Vec::new();
    for (audit, gated) in native_field(plan, "audit_gates")?
        .cast_into::<PyDict>()?
        .iter()
    {
        let audit: String = audit.extract()?;
        if ignored.contains(&audit) {
            continue;
        }
        let names: Vec<String> = gated
            .try_iter()?
            .map(|key| native_field(&key?, "name")?.extract())
            .collect::<PyResult<_>>()?;
        gates.push((audit, names));
    }
    gates.sort();
    Ok(gates)
}

/// The names of the Python functions the build registers on each connection, sorted.
pub(crate) fn connection_function_names(plan: &Bound<'_, PyAny>) -> PyResult<Vec<String>> {
    let mut names: Vec<String> = native_field(plan, "connection_functions")?
        .try_iter()?
        .map(|entry| native_field(&entry?, "name")?.extract())
        .collect::<PyResult<_>>()?;
    names.sort();
    Ok(names)
}

/// Show phase, order and identity without printing expanded variables or SQL literals.
pub(crate) fn run_hook_labels(plan: &Bound<'_, PyAny>) -> PyResult<Vec<String>> {
    let hooks = native_field(plan, "run_hooks")?.cast_into::<PyDict>()?;
    let mut labels: Vec<String> = Vec::new();
    for (phase, entries) in hooks.iter() {
        for (index, entry) in entries.try_iter()?.enumerate() {
            let entry = entry?;
            let name: Option<String> = native_field(&entry, "name")?.extract()?;
            let label = match name {
                None => "inline_sql".to_owned(),
                Some(name)
                    if entry
                        .is_instance(&record_class(plan.py(), RecordId::PythonHookEntry)?)? =>
                {
                    format!("python({name})")
                }
                Some(name) => format!("sql({name})"),
            };
            labels.push(format!("{phase}[{index}] {label}"));
        }
    }
    Ok(labels)
}

/// Python entry for `format_plan`; options not passed take their defaults.
#[python_entry("format_plan", keywords = PLAN_OPTIONS)]
fn format_plan_entry(arguments: KeywordArguments<'_>) -> PyResult<String> {
    let flag_or = |name: &str, default: bool| -> PyResult<bool> {
        if arguments.passed(name)? {
            arguments.flag(name)
        } else {
            Ok(default)
        }
    };
    let passed = |name: &str| -> PyResult<Option<Bound<'_, pyo3::PyAny>>> {
        if arguments.passed(name)? {
            arguments.value(name).map(Some)
        } else {
            Ok(None)
        }
    };
    format_plan(
        arguments.value("plan")?,
        (
            Some(arguments.value("display_options")?),
            passed("python_plan_entries")?,
        ),
        &PlanTextFlags {
            full_refresh: arguments.flag("full_refresh")?,
            use_color: flag_or("use_color", true)?,
            include_header: flag_or("include_header", true)?,
            include_direct_freshness_diagnostics: flag_or(
                "include_direct_freshness_diagnostics",
                true,
            )?,
            include_completion: arguments.flag("include_completion")?,
            changed_sections: passed("changed_sections")?
                .map(|sections| sections.extract())
                .transpose()?,
        },
    )
}
