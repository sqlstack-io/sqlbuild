//! The JSON plan document, read from the planner's output by attribute.

use crate::plan_output::main::any::any;
use crate::plan_output::main::dict::dict;
use crate::plan_output::main::future_cursor_safety::future_cursor_safety;
use crate::plan_output::main::items::items;
use crate::plan_output::main::maximum_start_safety::maximum_start_safety;
use crate::plan_output::main::text::text;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods, PyList, PyListMethods, PyString};

use crate::plan_output::_helpers::cursor_details::{CursorDetails, cursor_details, owner};
use crate::plan_output::_helpers::plan_text::entry_wait_changes;
use crate::plan_output::_helpers::plan_text::{audit_gates, audits_not_run};
use crate::plan_output::_helpers::plan_text::{model_config_diff, model_query_diff};
use crate::plan_output::_helpers::python_identity::{
    changed_modules, definition_source_text, dependency_source_text,
};
use crate::plan_output::_helpers::values::{
    enum_value, iso, list, mapped, optional_enum_value, relation_name,
};
use crate::plan_output::constants::CHANGED_KEY;
use crate::plan_output::main::format_plan_json::format_plan_json;
use dagnet_python::bindings::models::KeywordArguments;
use sqlbuild_core::plan_display::constants::SYNCED_COPY_KEY;
use sqlbuild_core::plan_display::main::diff_line_stats::diff_line_stats;
use sqlbuild_core::plan_display::models::DiffStats;
use sqlbuild_python_base::python_entry;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_front::cursor::main::scalars::sentinel_to_token::sentinel_to_token;

const MICROBATCH_MODE: &str = "microbatch";
const RENAMED_REASON: &str = "renamed";
const RENAMED_DECISION: &str = "renamed";
const VIEW_MATERIALIZATION: &str = "view";
const CHANGED_IDENTITY: &str = "changed";
/// The plan document field saying audit failures hold nothing back; present only when they do.
pub(crate) const IGNORE_AUDIT_FAILURES_KEY: &str = "ignore_audit_failures";

/// The row action and reason of a model that can't be planned.
pub(crate) const ERROR_ACTION: &str = "error";
pub(crate) const PLANNING_ERROR_REASON: &str = "planning_error";

const FORMAT_PLAN_JSON_OPTIONS: (&[&str], &[&str]) = (
    &["plan"],
    &["python_plan_entries", SYNCED_COPY_KEY, CHANGED_KEY],
);

fn token<'py>(bound: Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    Ok(PyString::new(bound.py(), &sentinel_to_token(&bound)?).into_any())
}

fn token_bounds<'py>(bounds: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    Ok(dict(
        bounds.py(),
        vec![
            ("start", token(native_field(bounds, "start")?)?),
            ("end", token(native_field(bounds, "end")?)?),
        ],
    )?
    .into_any())
}

/// `_serialize_cursor_details`: requested, resolved and deferred cursor-plan state.
fn cursor_json<'py>(py: Python<'py>, details: &CursorDetails<'py>) -> PyResult<Bound<'py, PyAny>> {
    let resolved: Bound<'py, PyAny> = match &details.resolved_bounds {
        Some(bounds) => token_bounds(bounds)?,
        None => py.None().into_bound(py),
    };
    Ok(dict(
        py,
        vec![
            (
                "requested_bounds",
                dict(
                    py,
                    vec![
                        ("start", any(py, details.requested_start.clone())?),
                        ("end", any(py, details.requested_end.clone())?),
                    ],
                )?
                .into_any(),
            ),
            ("bounds_owner", any(py, owner(details))?),
            ("resolution_status", any(py, details.resolution_status)?),
            ("resolved_bounds", resolved),
            ("declared_grain", any(py, details.declared_grain.clone())?),
            ("effective_grain", any(py, details.effective_grain.clone())?),
            (
                "declared_batch_size",
                any(py, details.declared_batch_size.clone())?,
            ),
            (
                "effective_batch_size",
                any(py, details.effective_batch_size.clone())?,
            ),
            ("planned_batch_count", any(py, details.planned_batch_count)?),
            ("empty_inputs", list(&details.empty_inputs)?),
            (
                "waiting_on_empty_inputs",
                any(py, details.waiting_on_empty_inputs)?,
            ),
        ],
    )?
    .into_any())
}

fn identity_status(entry: &Bound<'_, PyAny>) -> PyResult<&'static str> {
    let expected: Bound<'_, PyAny> = native_field(entry, "fingerprint_version_hash")?;
    let built: Bound<'_, PyAny> = native_field(entry, "previous_version_hash")?;
    Ok(if expected.is_none() {
        "unknown"
    } else if built.is_none() {
        "missing"
    } else if built.eq(&expected)? {
        "current"
    } else {
        "stale"
    })
}

/// The safety evidence of the microbatch range when it has some, else of the cursor bounds.
fn evidence<'py>(entry: &Bound<'py, PyAny>, field: &str) -> PyResult<Bound<'py, PyAny>> {
    let microbatch_range: Bound<'py, PyAny> = native_field(entry, "microbatch_range")?;
    if !microbatch_range.is_none() {
        let found: Bound<'py, PyAny> = native_field(&microbatch_range, field)?;
        if !found.is_none() {
            return Ok(found);
        }
    }
    let bounds: Bound<'py, PyAny> = native_field(entry, "cursor_bounds")?;
    if bounds.is_none() {
        return Ok(bounds);
    }
    native_field(&bounds, field)
}

fn microbatch_state<'py>(entry: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = entry.py();
    let state: Bound<'py, PyDict> = dict(
        py,
        vec![
            ("completion_tracking", any(py, "universal")?),
            (
                "batch_concurrency",
                native_field(entry, "batch_concurrency")?,
            ),
            (
                "unaccounted_partition_policy",
                native_field(entry, "unaccounted_partition_policy")?,
            ),
            ("reconciliation", any(py, "runtime")?),
        ],
    )?;
    let limit: Bound<'py, PyAny> = native_field(entry, "microbatch_limit")?;
    if !limit.is_none() {
        state.set_item("limit", limit)?;
        state.set_item("count", native_field(entry, "microbatch_limit_count")?)?;
        state.set_item(
            "action",
            optional_enum_value(&native_field(entry, "microbatch_limit_action")?)?,
        )?;
        state.set_item("warning", native_field(entry, "microbatch_limit_warning")?)?;
    }
    Ok(state.into_any())
}

pub(crate) fn model_json<'py>(entry: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = entry.py();
    let model: Bound<'py, PyDict> = dict(
        py,
        vec![
            ("name", native_field(entry, "name")?),
            (
                "relative_path",
                native_field(entry, "relative_path")?.str()?.into_any(),
            ),
            (
                "materialization_type",
                enum_value(entry, "materialization_type")?,
            ),
            ("action", enum_value(entry, "action")?),
            ("reason", enum_value(entry, "reason")?),
            (
                "expected_version_hash",
                native_field(entry, "fingerprint_version_hash")?,
            ),
            (
                "built_version_hash",
                native_field(entry, "previous_version_hash")?,
            ),
            (
                "built_version_present",
                any(py, !native_field(entry, "previous_version_hash")?.is_none())?,
            ),
            ("identity_status", any(py, identity_status(entry)?)?),
        ],
    )?;
    for key in ["incremental_strategy", "incremental_mode"] {
        let value: Bound<'py, PyAny> = native_field(entry, key)?;
        if !value.is_none() {
            model.set_item(key, value)?;
        }
    }
    if native_field(entry, "incremental_mode")?.eq(MICROBATCH_MODE)? {
        model.set_item("microbatch_state", microbatch_state(entry)?)?;
    }
    for key in ["cursor_column", "cursor_type"] {
        let value: Bound<'py, PyAny> = native_field(entry, key)?;
        if !value.is_none() {
            model.set_item(key, value)?;
        }
    }
    let bounds: Bound<'py, PyAny> = native_field(entry, "cursor_bounds")?;
    if !bounds.is_none() {
        model.set_item("cursor_bounds", token_bounds(&bounds)?)?;
    }
    let future: Bound<'py, PyAny> = future_cursor_safety(&evidence(entry, "future_safety")?)?;
    if !future.is_none() {
        model.set_item("future_cursor_safety", future)?;
    }
    let maximum: Bound<'py, PyAny> =
        maximum_start_safety(&evidence(entry, "maximum_start_safety")?)?;
    if !maximum.is_none() {
        model.set_item("maximum_start_safety", maximum)?;
    }
    if let Some(details) = cursor_details(entry)? {
        model.set_item("cursor", cursor_json(py, &details)?)?;
    }
    let backfill: Bound<'py, PyAny> = native_field(entry, "backfill")?;
    model.set_item(
        "backfill",
        dict(
            py,
            vec![
                ("action", enum_value(&backfill, "action")?),
                ("duration", native_field(&backfill, "duration")?),
            ],
        )?,
    )?;
    if native_field(entry, "reason")?.eq(RENAMED_REASON)?
        && native_field(entry, "query_changed")?.is_truthy()?
    {
        model.set_item("query_changed", true)?;
    }
    let changed_functions: Bound<'py, PyAny> = native_field(entry, "changed_functions")?;
    if changed_functions.is_truthy()? {
        model.set_item("changed_functions", list(&changed_functions)?)?;
    }
    let reinitialised_by: Bound<'py, PyAny> = native_field(entry, "reinitialised_by")?;
    if !reinitialised_by.is_none() {
        model.set_item("reinitialised_by", reinitialised_by)?;
    }
    if native_field(entry, "dynamic_paused")?.is_truthy()? {
        model.set_item("paused", true)?;
    }
    let qualified: Bound<'py, PyAny> =
        native_field(&native_field(entry, "destination")?, "qualified_name")?;
    if !qualified.is_none() {
        model.set_item("qualified_name", qualified)?;
    }
    let reason: String = text(&native_field(&native_field(entry, "reason")?, "value")?)?;
    if let Some(diff) = model_query_diff(entry, &reason)? {
        model.set_item("query_diff", diff)?;
    }
    if let Some(diff) = model_config_diff(entry, &reason)? {
        model.set_item("config_diff", diff)?;
    }
    let findings: Bound<'py, PyAny> = native_field(entry, "schema_findings")?;
    if findings.is_truthy()? {
        model.set_item(
            "schema_findings",
            mapped(&findings, |finding| {
                Ok(dict(
                    py,
                    vec![
                        ("kind", enum_value(finding, "kind")?),
                        ("column", native_field(finding, "column_name")?),
                        ("expected_type", native_field(finding, "expected_type")?),
                        ("actual_type", native_field(finding, "actual_type")?),
                    ],
                )?
                .into_any())
            })?,
        )?;
    }
    let hints: Bound<'py, PyAny> = native_field(entry, "column_rename_hints")?;
    if hints.is_truthy()? {
        model.set_item(
            "column_rename_hints",
            mapped(&hints, |hint| {
                Ok(dict(
                    py,
                    vec![
                        ("column", native_field(hint, "added_column")?),
                        (
                            "candidates",
                            list(&native_field(hint, "candidate_columns")?)?,
                        ),
                        ("identical", native_field(hint, "identical")?),
                        ("hint", native_field(hint, "message")?),
                    ],
                )?
                .into_any())
            })?,
        )?;
    }
    let skip_reason: Bound<'py, PyAny> = native_field(entry, "skip_reason")?;
    if !skip_reason.is_none() {
        model.set_item("skip_reason", skip_reason)?;
    }
    let planning_error: Bound<'py, PyAny> = native_field(entry, "planning_error")?;
    if !planning_error.is_none() {
        model.set_item("action", ERROR_ACTION)?;
        model.set_item("reason", PLANNING_ERROR_REASON)?;
        model.set_item(
            "error",
            dict(
                py,
                vec![
                    ("code", native_field(&planning_error, "code")?),
                    ("message", native_field(&planning_error, "message")?),
                    ("help", native_field(&planning_error, "help")?),
                ],
            )?,
        )?;
    }
    Ok(model.into_any())
}

fn with_qualified_name<'py>(
    item: Bound<'py, PyDict>,
    entry: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let qualified: Bound<'py, PyAny> =
        native_field(&native_field(entry, "destination")?, "qualified_name")?;
    if !qualified.is_none() {
        item.set_item("qualified_name", qualified)?;
    }
    Ok(item.into_any())
}

pub(crate) fn seed_json<'py>(entry: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = entry.py();
    with_qualified_name(
        dict(
            py,
            vec![
                ("name", native_field(entry, "name")?),
                ("reason", enum_value(entry, "reason")?),
            ],
        )?,
        entry,
    )
}

/// A planned load: what it loads, and SQLLoad's plan lines.
pub(crate) fn load_json<'py>(entry: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = entry.py();
    Ok(dict(
        py,
        vec![
            ("name", native_field(entry, "name")?),
            ("every_table", native_field(entry, "every_table")?),
            ("sources", native_field(entry, "sources")?),
            ("is_reload", native_field(entry, "is_reload")?),
            ("plan", native_field(entry, "plan_lines")?),
        ],
    )?
    .into_any())
}

/// A planned sink: what it will do, whether it reloads, why it delivers nothing when it doesn't, and what its full `replace` drops from its existing table, or why that wasn't checked.
pub(crate) fn sink_json<'py>(entry: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = entry.py();
    let sink: Bound<'py, PyDict> = dict(
        py,
        vec![
            ("name", native_field(entry, "name")?),
            ("model", native_field(entry, "model")?),
            ("sink", native_field(entry, "sink")?),
            ("action", native_field(entry, "action")?),
            ("reload", native_field(entry, "reload")?),
            ("full_refresh", native_field(entry, "full_refresh")?),
        ],
    )?;
    let reason: Bound<'py, PyAny> = native_field(entry, "reason")?;
    if !reason.is_none() {
        sink.set_item("reason", reason)?;
    }
    let window: Bound<'py, PyAny> = native_field(entry, "window")?;
    if !window.is_none() {
        sink.set_item("window", window)?;
    }
    let mut changes: Vec<Bound<'py, PyAny>> = Vec::new();
    for change in native_field(entry, "changes")?.try_iter()? {
        let change: Bound<'py, PyAny> = change?;
        changes.push(
            dict(
                py,
                vec![
                    ("change", change.get_item(0)?),
                    ("name", change.get_item(1)?),
                    ("detail", change.get_item(2)?),
                ],
            )?
            .into_any(),
        );
    }
    if !changes.is_empty() {
        sink.set_item("changes", changes)?;
    }
    let unchecked: Bound<'py, PyAny> = native_field(entry, "changes_unchecked")?;
    if !unchecked.is_none() {
        sink.set_item("changes_not_checked", unchecked)?;
    }
    Ok(sink.into_any())
}

pub(crate) fn source_load_json<'py>(entry: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = entry.py();
    let load: Bound<'py, PyDict> = dict(
        py,
        vec![
            ("name", native_field(entry, "name")?),
            ("loader", native_field(entry, "loader")?),
            ("kind", enum_value(entry, "resource_kind")?),
            ("target", native_field(entry, "destination")?),
            ("is_reload", native_field(entry, "is_reload")?),
        ],
    )?;
    let strategy: Bound<'py, PyAny> = native_field(entry, "write_strategy")?;
    if !strategy.is_none() {
        load.set_item("write_strategy", native_field(&strategy, "value")?)?;
    }
    let cursor: Bound<'py, PyAny> = native_field(entry, "cursor_column")?;
    if !cursor.is_none() {
        load.set_item("cursor_column", cursor)?;
    }
    let unique_key: Bound<'py, PyAny> = native_field(entry, "unique_key")?;
    if unique_key.is_truthy()? {
        load.set_item("unique_key", unique_key)?;
    }
    Ok(load.into_any())
}

pub(crate) fn function_json<'py>(entry: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = entry.py();
    let columns: Bound<'py, PyAny> = native_field(entry, "return_columns")?;
    with_qualified_name(
        dict(
            py,
            vec![
                ("name", native_field(entry, "name")?),
                (
                    "relative_path",
                    native_field(entry, "relative_path")?.str()?.into_any(),
                ),
                ("language", enum_value(entry, "language")?),
                (
                    "return_kind",
                    any(
                        py,
                        if columns.is_truthy()? {
                            "table"
                        } else {
                            "scalar"
                        },
                    )?,
                ),
                ("returns", native_field(entry, "returns")?),
                (
                    "return_columns",
                    mapped(&columns, |column| {
                        Ok(dict(
                            py,
                            vec![
                                ("name", native_field(column, "name")?),
                                ("type", native_field(column, "type")?),
                            ],
                        )?
                        .into_any())
                    })?,
                ),
            ],
        )?,
        entry,
    )
}

pub(crate) fn warning_json<'py>(warning: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = warning.py();
    let item: Bound<'py, PyDict> = dict(
        py,
        vec![
            ("severity", enum_value(warning, "severity")?),
            ("message", native_field(warning, "message")?),
        ],
    )?;
    for key in ["model_name", "code", "help"] {
        let value: Bound<'py, PyAny> = native_field(warning, key)?;
        if !value.is_none() {
            item.set_item(key, value)?;
        }
    }
    Ok(item.into_any())
}

/// `difflib.unified_diff` between two texts, each line without its newline.
pub(crate) fn unified_diff<'py>(
    py: Python<'py>,
    previous: &str,
    current: &str,
) -> PyResult<Vec<String>> {
    let lines = |text: &str| -> PyResult<Bound<'py, PyAny>> {
        PyString::new(py, text).call_method1("splitlines", (true,))
    };
    let keywords: Bound<'py, PyDict> = PyDict::new(py);
    keywords.set_item("fromfile", "previous")?;
    keywords.set_item("tofile", "current")?;
    let diff: Bound<'py, PyAny> = py
        .import("difflib")?
        .getattr("unified_diff")?
        .call((lines(previous)?, lines(current)?), Some(&keywords))?;
    let mut rendered: Vec<String> = Vec::new();
    for line in diff.try_iter()? {
        let line: String = line?.extract()?;
        rendered.push(line.trim_end_matches('\n').to_owned());
    }
    Ok(rendered)
}

/// The changed identity's line diffs, by part: `source` and `dependency`.
fn identity_diffs(entry: &Bound<'_, PyAny>) -> PyResult<Vec<(&'static str, Vec<String>)>> {
    let mut diffs: Vec<(&'static str, Vec<String>)> = Vec::new();
    if !native_field(entry, "identity_status")?.eq(CHANGED_IDENTITY)? {
        return Ok(diffs);
    }
    let pairs = [
        (
            "source",
            definition_source_text(&native_field(entry, "previous_definition_json")?)?,
            definition_source_text(&native_field(entry, "current_definition_json")?)?,
        ),
        (
            "dependency",
            dependency_source_text(&native_field(entry, "previous_metadata_json")?)?,
            dependency_source_text(&native_field(entry, "current_metadata_json")?)?,
        ),
    ];
    for (part, previous, current) in pairs {
        if let (Some(previous), Some(current)) = (previous, current)
            && previous != current
        {
            let diff: Vec<String> = unified_diff(entry.py(), &previous, &current)?;
            if !diff.is_empty() {
                diffs.push((part, diff));
            }
        }
    }
    Ok(diffs)
}

/// A Python node's plan row; with `counts`, as in a location's plan, its identity diffs as line counts, since a shared helper's diff repeats in every node that reaches it.
pub(crate) fn python_entry_json<'py>(
    entry: &Bound<'py, PyAny>,
    counts: bool,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = entry.py();
    let item: Bound<'py, PyDict> = dict(
        py,
        vec![
            ("name", native_field(entry, "name")?),
            ("kind", enum_value(entry, "kind")?),
            ("phase", enum_value(entry, "phase")?),
            ("identity_status", enum_value(entry, "identity_status")?),
        ],
    )?;
    let diffs: Vec<(&'static str, Vec<String>)> = identity_diffs(entry)?;
    if !diffs.is_empty() {
        let parts: Bound<'py, PyDict> = PyDict::new(py);
        for (part, diff) in diffs {
            if counts {
                let stats: DiffStats = diff_line_stats(&diff);
                let counted: Bound<'py, PyDict> = PyDict::new(py);
                counted.set_item("added", stats.added)?;
                counted.set_item("removed", stats.removed)?;
                counted.set_item("whitespace_only", stats.whitespace_only)?;
                parts.set_item(part, counted)?;
            } else {
                parts.set_item(format!("{part}_diff"), diff)?;
            }
        }
        let key: &str = if counts {
            "identity_diff_stats"
        } else {
            "identity_diff"
        };
        item.set_item(key, parts)?;
    }
    if native_field(entry, "identity_status")?.eq(CHANGED_IDENTITY)? {
        let modules: Vec<String> = changed_modules(entry)?;
        if !modules.is_empty() {
            item.set_item("changed_modules", modules)?;
        }
    }
    let changes: Vec<String> =
        entry_wait_changes(entry, &native_field(entry, "name")?.extract::<String>()?)?;
    if !changes.is_empty() {
        item.set_item("wait_changes", changes)?;
    }
    let skip_reason: Option<String> = native_field(entry, "skip_reason")?.extract()?;
    if let Some(skip_reason) = skip_reason {
        item.set_item("skip_reason", skip_reason)?;
    }
    Ok(item.into_any())
}

/// One provider usage: provider, `(kind, name, parameter)` consumer, annotation class and module.
struct Usage<'py> {
    provider: String,
    consumer: (String, String, String),
    class_name: Bound<'py, PyAny>,
    module: Bound<'py, PyAny>,
}

pub(crate) fn providers_json<'py>(
    plan: &Bound<'py, PyAny>,
    python_entries: &[Bound<'py, PyAny>],
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = plan.py();
    let mut usages: Vec<Usage<'py>> = Vec::new();
    for usage in items(&native_field(plan, "provider_usages")?)? {
        usages.push(Usage {
            provider: text(&native_field(&usage, "provider_name")?)?,
            consumer: (
                text(&native_field(&usage, "consumer_kind")?)?,
                text(&native_field(&usage, "consumer_name")?)?,
                text(&native_field(&usage, "parameter_name")?)?,
            ),
            class_name: native_field(&usage, "annotation_class_name")?,
            module: native_field(&usage, "annotation_module")?,
        });
    }
    for entry in python_entries {
        let kind: String = text(&enum_value(entry, "kind")?)?;
        let name: String = text(&native_field(entry, "name")?)?;
        for usage in items(&native_field(entry, "provider_usages")?)? {
            usages.push(Usage {
                provider: text(&native_field(&usage, "provider_name")?)?,
                consumer: (
                    kind.clone(),
                    name.clone(),
                    text(&native_field(&usage, "parameter_name")?)?,
                ),
                class_name: native_field(&usage, "annotation_class_name")?,
                module: native_field(&usage, "annotation_module")?,
            });
        }
    }
    usages.sort_by(|left, right| {
        (&left.provider, &left.consumer).cmp(&(&right.provider, &right.consumer))
    });
    let providers: Bound<'py, PyList> = PyList::empty(py);
    let mut current: Option<(String, Bound<'py, PyList>)> = None;
    for Usage {
        provider,
        consumer: (kind, name, parameter),
        class_name,
        module,
    } in usages
    {
        if current.as_ref().is_none_or(|(open, _)| *open != provider) {
            let used_by: Bound<'py, PyList> = PyList::empty(py);
            providers.append(dict(
                py,
                vec![
                    ("name", any(py, provider.as_str())?),
                    ("used_by", used_by.clone().into_any()),
                ],
            )?)?;
            current = Some((provider, used_by));
        }
        let usage: Bound<'py, PyDict> = dict(
            py,
            vec![
                ("kind", any(py, kind)?),
                ("name", any(py, name)?),
                ("parameter", any(py, parameter)?),
            ],
        )?;
        if !class_name.is_none() || !module.is_none() {
            usage.set_item(
                "annotation",
                dict(py, vec![("class_name", class_name), ("module", module)])?,
            )?;
        }
        if let Some((_, used_by)) = &current {
            used_by.append(usage)?;
        }
    }
    Ok(providers.into_any())
}

pub(crate) fn old_name_json<'py>(entry: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = entry.py();
    Ok(dict(
        py,
        vec![
            ("model", native_field(entry, "model_name")?),
            ("action", enum_value(entry, "action")?),
            ("view", relation_name(&native_field(entry, "origin")?)?),
            (
                "reads",
                relation_name(&native_field(entry, "destination")?)?,
            ),
            ("expires_at", iso(&native_field(entry, "expires_at")?)?),
            (
                "column_aliases",
                py.import("builtins")?
                    .getattr("dict")?
                    .call1((native_field(entry, "column_aliases")?,))?,
            ),
            ("grants_copied", native_field(entry, "grants_copied")?),
            ("reason", native_field(entry, "reason")?),
        ],
    )?
    .into_any())
}

pub(crate) fn migrations_json<'py>(plan: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = plan.py();
    let old_names: Bound<'py, PyDict> = PyDict::new(py);
    for entry in items(&native_field(plan, "old_name_view_entries")?)? {
        old_names.set_item(native_field(&entry, "model_name")?, entry)?;
    }
    let materializations: Bound<'py, PyDict> = PyDict::new(py);
    for entry in items(&native_field(plan, "model_entries")?)? {
        materializations.set_item(
            native_field(&entry, "name")?,
            native_field(&entry, "materialization_type")?.str()?,
        )?;
    }
    mapped(&native_field(plan, "migration_entries")?, |entry| {
        let model: Bound<'py, PyAny> = native_field(entry, "model_name")?;
        let transfer: Bound<'py, PyAny> = native_field(entry, "transfer")?;
        let completed_at: Bound<'py, PyAny> = native_field(entry, "completed_at")?;
        let transfer_value: Bound<'py, PyAny> = if !transfer.is_none() {
            native_field(&transfer, "value")?
        } else if !native_field(entry, "decision")?.eq(RENAMED_DECISION)? || !completed_at.is_none()
        {
            py.None().into_bound(py)
        } else {
            let view: bool = materializations
                .get_item(&model)?
                .is_some_and(|kind| kind.eq(VIEW_MATERIALIZATION).unwrap_or(false));
            any(py, if view { "recreate" } else { "rebuild" })?
        };
        let old_name: Bound<'py, PyAny> = match old_names.get_item(&model)? {
            Some(old_name) => old_name_json(&old_name)?,
            None => py.None().into_bound(py),
        };
        Ok(dict(
            py,
            vec![
                ("kind", any(py, "model_migration")?),
                ("model", model.clone()),
                ("discovery", enum_value(entry, "discovery")?),
                ("decision", enum_value(entry, "decision")?),
                ("compatibility", enum_value(entry, "compatibility")?),
                (
                    "compatibility_findings",
                    list(&native_field(entry, "compatibility_findings")?)?,
                ),
                ("origin_model", native_field(entry, "origin_model")?),
                ("origin", relation_name(&native_field(entry, "origin")?)?),
                (
                    "destination",
                    relation_name(&native_field(entry, "destination")?)?,
                ),
                ("target", native_field(entry, "target_name")?),
                (
                    "origin_version_hash",
                    native_field(entry, "origin_version_hash")?,
                ),
                ("transfer", transfer_value),
                (
                    "transfer_fallback",
                    optional_enum_value(&native_field(entry, "transfer_fallback")?)?,
                ),
                (
                    "storage_transition",
                    native_field(entry, "storage_transition")?,
                ),
                (
                    "promotion",
                    optional_enum_value(&native_field(entry, "promotion")?)?,
                ),
                ("completed_at", iso(&completed_at)?),
                ("old_name", old_name),
            ],
        )?
        .into_any())
    })
}

pub(crate) fn column_migrations_json<'py>(plan: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = plan.py();
    mapped(&native_field(plan, "column_migration_entries")?, |entry| {
        Ok(dict(
            py,
            vec![
                ("kind", any(py, "column_migration")?),
                ("model", native_field(entry, "model_name")?),
                (
                    "relation",
                    relation_name(&native_field(entry, "destination")?)?,
                ),
                ("origin_column", native_field(entry, "origin_column")?),
                (
                    "destination_column",
                    native_field(entry, "destination_column")?,
                ),
                ("discovery", enum_value(entry, "discovery")?),
                ("decision", enum_value(entry, "decision")?),
                ("target", native_field(entry, "target_name")?),
                ("completed_at", iso(&native_field(entry, "completed_at")?)?),
            ],
        )?
        .into_any())
    })
}

pub(crate) fn retention_json<'py>(plan: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = plan.py();
    mapped(&native_field(plan, "retention_entries")?, |entry| {
        let request: Bound<'py, PyAny> = native_field(entry, "request")?;
        Ok(dict(
            py,
            vec![
                ("scope", enum_value(&request, "scope")?),
                ("database", native_field(&request, "database")?),
                ("schema", native_field(&request, "schema")?),
                ("name", native_field(&request, "name")?),
                ("models", native_field(entry, "model_names")?),
                ("desired_days", native_field(&request, "desired_days")?),
                ("actual_days", native_field(entry, "actual_days")?),
                ("effective_days", native_field(entry, "effective_days")?),
                ("source", native_field(entry, "source")?),
                ("direction", enum_value(entry, "direction")?),
                ("phase", enum_value(entry, "phase")?),
                ("statements", native_field(entry, "statements")?),
                (
                    "irreversible_warning",
                    native_field(entry, "irreversible_warning")?,
                ),
                ("decrease_policy", native_field(entry, "decrease_policy")?),
            ],
        )?
        .into_any())
    })
}

pub(crate) fn table_type_json<'py>(plan: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = plan.py();
    mapped(&native_field(plan, "table_type_entries")?, |entry| {
        Ok(dict(
            py,
            vec![
                ("kind", any(py, "table_type_conversion")?),
                ("model", native_field(entry, "model_name")?),
                ("desired_type", native_field(entry, "desired_type")?),
                ("actual_type", native_field(entry, "actual_type")?),
                ("source", native_field(entry, "source")?),
                ("downgrade", native_field(entry, "downgrade")?),
                ("downgrade_policy", native_field(entry, "downgrade_policy")?),
                (
                    "irreversible_warning",
                    native_field(entry, "irreversible_warning")?,
                ),
            ],
        )?
        .into_any())
    })
}

/// `[{"name": …, "missing": […]}]`, by name: the end-of-build audits that won't run and the reads they miss.
pub(crate) fn audits_not_run_json<'py>(
    py: Python<'py>,
    plan: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let items = PyList::empty(py);
    for (name, missing) in audits_not_run(plan)? {
        let item = PyDict::new(py);
        item.set_item("name", name)?;
        item.set_item("missing", missing)?;
        items.append(item)?;
    }
    Ok(items.into_any())
}

/// `{audit: [model, …]}`: each gating end-of-build audit and the models it holds back until it passes.
pub(crate) fn audit_gates_json<'py>(
    py: Python<'py>,
    plan: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let gates = PyDict::new(py);
    for (audit, gated) in audit_gates(plan)? {
        gates.set_item(audit, gated)?;
    }
    Ok(gates.into_any())
}

/// The plan's warnings, then the refusal of each load or sink its identity can't write.
pub(crate) fn plan_findings<'py>(plan: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let findings: Bound<'py, PyList> = PyList::empty(plan.py());
    for warning in native_field(plan, "warnings")?.try_iter()? {
        findings.append(warning?)?;
    }
    for entries in ["source_load_entries", "load_entries", "sink_entries"] {
        for entry in items(&native_field(plan, entries)?)? {
            let refusal: Bound<'py, PyAny> = native_field(&entry, "privilege_refusal")?;
            if !refusal.is_none() {
                findings.append(refusal)?;
            }
        }
    }
    Ok(findings.into_any())
}

/// Python entry for `format_plan_json`; options not passed take their defaults.
#[python_entry("format_plan_json", keywords = FORMAT_PLAN_JSON_OPTIONS)]
fn format_plan_json_keywords(arguments: KeywordArguments<'_>) -> PyResult<String> {
    let passed = |name: &str| -> PyResult<Option<Bound<'_, PyAny>>> {
        if arguments.passed(name)? {
            arguments.value(name).map(Some)
        } else {
            Ok(None)
        }
    };
    format_plan_json(
        arguments.value("plan")?,
        passed("python_plan_entries")?,
        passed(SYNCED_COPY_KEY)?,
        passed(CHANGED_KEY)?,
    )
}
