//! The plan entries of a build's selected model sinks: what each will do on the target, and why when it delivers nothing.

use std::collections::{BTreeMap, HashMap};

use dagnet_core::text::main::glob_match::glob_match;
use dagnet_selector_syntax::selector::constants::NODE_KIND_KIND;
use dagnet_selector_syntax::selector::main::parse_selector::parse_selector;
use dagnet_selector_syntax::selector::models::ParsedSelector;
use pyo3::IntoPyObjectExt;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyString, PyStringMethods};
use sqlbuild_model_config::model_sinks::models::ModelSinkEntry;
use sqlbuild_python_base::records::main::construct::new_error_with_fields::new_error_with_fields;
use sqlbuild_python_base::records::main::construct::new_object_key::new_object_key;
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::{ErrorId, RecordId};
use sqlbuild_python_front::compile_driver::main::configured_target_sinks::configured_target_sinks;
use sqlbuild_python_front::compile_driver::main::sink_connection_kinds::sink_connection_kinds;
use sqlbuild_python_front::compile_driver::models::{ProjectConfiguration, TargetSinks};
use sqlbuild_python_front::declared_targets::main::off_target::off_target;
use sqlbuild_python_front::declared_targets::main::off_target_reason::off_target_reason;
use sqlbuild_python_project::compiled_views::main::project::compiled_models::compiled_models;
use sqlbuild_python_project::graph::main::project::model_sinks::model_sinks;

use crate::compile_driver::constants::{
    FULL_REFRESH_REASON, POSTGRES_KIND, POSTGRES_SINK_RELOAD_CODE, RELOAD_ACTION, SINK_RESOURCE,
    SKIP_ACTION, SKIPPED_ACTION,
};

/// The `SinkPlanEntry` of each `selected` sink of `project`'s models, in project order, on the project's target, or the refusal of a reload into Postgres, which SQLLoad can't do in place yet.
pub(crate) fn sink_entries<'py>(
    discovered: &Bound<'py, PyAny>,
    project: &Bound<'py, PyAny>,
    plan: &Bound<'py, PyAny>,
    selected: &HashMap<String, bool>,
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    let py: Python<'py> = project.py();
    let target: Option<String> = native_field(project, "effective_target_name")?.extract()?;
    let (project_dir, project_config, local_config) = (
        native_field(discovered, "project_dir")?,
        native_field(discovered, "project_config")?,
        native_field(discovered, "local_config")?,
    );
    let config = ProjectConfiguration {
        project_dir: &project_dir,
        project_config: &project_config,
        local_config: &local_config,
    };
    let targets: BTreeMap<String, TargetSinks> = configured_target_sinks(&config)?;
    let kinds: BTreeMap<String, String> = match target
        .as_deref()
        .and_then(|target| Some((target, targets.get(target)?)))
    {
        Some((target, sinks)) => sink_connection_kinds(&config, target, &sinks.sinks)?,
        None => BTreeMap::new(),
    };
    let built: HashMap<String, Result<bool, String>> = built_models(plan)?;
    let mut entries: Vec<Bound<'py, PyAny>> = Vec::new();
    for model in compiled_models(project)?.try_iter()? {
        for (model, entry) in model_sinks(&model?)? {
            let name: String = format!("{model}.{}", entry.sink);
            let Some(explicit) = selected.get(&name).copied() else {
                continue;
            };
            let (action, reason) = sink_action(
                &entry,
                (
                    target.as_deref(),
                    sink_enabled(&targets, target.as_deref(), &entry.sink),
                ),
                (&model, built.get(&model).cloned()),
            );
            if action == RELOAD_ACTION
                && kinds.get(&entry.sink).map(String::as_str) == Some(POSTGRES_KIND)
            {
                return Err(new_error_with_fields(
                    py,
                    ErrorId::PlannerInput,
                    (
                        &format!(
                            "a full refresh of {model} can't reload its Postgres sink {name} yet; \
                             SQLLoad's in-place reload for Postgres is still to come"
                        ),
                        Some(POSTGRES_SINK_RELOAD_CODE),
                        Some(
                            "set `full_refresh false` on the sink to keep its normal write, \
                             or reload the destination yourself",
                        ),
                    ),
                    &[],
                ));
            }
            entries.push(sink_plan_entry(
                py,
                (&model, &entry, explicit),
                (action, reason),
            )?);
        }
    }
    Ok(entries)
}

/// Whether `target` leaves `sink` on: a sink its `[targets.<target>.sinks.<sink>]` table doesn't switch off is on.
fn sink_enabled(targets: &BTreeMap<String, TargetSinks>, target: Option<&str>, sink: &str) -> bool {
    target
        .and_then(|target| targets.get(target)?.sinks.get(sink))
        .is_none_or(|sink| sink.enabled)
}

/// What `entry` will do: nothing when its `targets` leave out `target`, the target switches it off or the plan skips its `model`, else deliver from this run's model, reloading on its full refresh unless the entry opts out, or from the existing table when the run doesn't select its model.
fn sink_action(
    entry: &ModelSinkEntry,
    (target, enabled): (Option<&str>, bool),
    (model, run): (&str, Option<Result<bool, String>>),
) -> (&'static str, Option<String>) {
    if let Some(listed) = entry.targets.as_deref()
        && off_target(listed, target)
    {
        return ("not_on_target", Some(off_target_reason(listed)));
    }
    if !enabled {
        return (
            "disabled",
            Some(format!("disabled on {}", target.unwrap_or_default())),
        );
    }
    let action: &'static str = match run {
        None => "existing_table",
        Some(Err(reason)) => {
            return (
                SKIPPED_ACTION,
                Some(format!(
                    "skipped: {model} wasn't built ({})",
                    reason.replace('_', " ")
                )),
            );
        }
        Some(Ok(true)) if entry.full_refresh => RELOAD_ACTION,
        Some(Ok(true)) => "no_reload",
        Some(Ok(false)) => "deliver",
    };
    (action, None)
}

/// Each selected model of the plan, by name: whether it runs as a full refresh, or the planner's reason when it skips the model.
fn built_models(plan: &Bound<'_, PyAny>) -> PyResult<HashMap<String, Result<bool, String>>> {
    let mut built: HashMap<String, Result<bool, String>> = HashMap::new();
    for entry in native_field(plan, "model_entries")?.try_iter()? {
        let entry: Bound<'_, PyAny> = entry?;
        let action: String = native_field(&native_field(&entry, "action")?, "value")?.extract()?;
        let reason: String = native_field(&native_field(&entry, "reason")?, "value")?.extract()?;
        let run: Result<bool, String> = match action == SKIP_ACTION {
            true => Err(reason),
            false => Ok(reason == FULL_REFRESH_REASON),
        };
        built.insert(native_field(&entry, "name")?.extract()?, run);
    }
    Ok(built)
}

/// The `<model>.<sink>` names of the sinks the plan selects, each with whether `select` names it as a sink rather than through its model.
pub(crate) fn selected_sinks(
    plan: &Bound<'_, PyAny>,
    select: &[String],
) -> PyResult<HashMap<String, bool>> {
    let named: Vec<ParsedSelector> = select
        .iter()
        .flat_map(|group| group.split_whitespace())
        .flat_map(|token| token.split(','))
        .map(|part| parse_selector(part).map_err(|error| PyValueError::new_err(error.message)))
        .collect::<PyResult<_>>()?;
    let mut selected: HashMap<String, bool> = HashMap::new();
    for key in native_field(plan, "selected_keys")?.try_iter()? {
        let key: Bound<'_, PyAny> = key?;
        if native_field(&key, "resource_type")?.str()?.to_cow()? == SINK_RESOURCE {
            let name: String = native_field(&key, "name")?.extract()?;
            let explicit: bool = named.iter().any(|parsed| names_sink(parsed, &name));
            selected.insert(name, explicit);
        }
    }
    Ok(selected)
}

/// Whether `parsed` names sink `name` itself: `sink:<model>.<sink>`, a glob of it, or `kind:sink`.
fn names_sink(parsed: &ParsedSelector, name: &str) -> bool {
    match parsed {
        ParsedSelector::Kind { kind, value, .. } => {
            (kind == SINK_RESOURCE && glob_match(name, value))
                || (kind == NODE_KIND_KIND && value == SINK_RESOURCE)
        }
        ParsedSelector::Path { .. } => false,
    }
}

/// The `SinkPlanEntry` of `model`'s sink `entry`, which will do `action`, for `reason` when it delivers nothing.
fn sink_plan_entry<'py>(
    py: Python<'py>,
    (model, entry, explicit): (&str, &ModelSinkEntry, bool),
    (action, reason): (&str, Option<String>),
) -> PyResult<Bound<'py, PyAny>> {
    let name: String = format!("{model}.{}", entry.sink);
    new_record_with(
        py,
        RecordId::SinkPlanEntry,
        &[
            ("key", new_object_key(py, (SINK_RESOURCE, &name))?),
            ("name", PyString::new(py, &name).into_any()),
            ("model", PyString::new(py, model).into_any()),
            ("sink", PyString::new(py, &entry.sink).into_any()),
            ("action", PyString::new(py, action).into_any()),
            ("reason", reason.into_bound_py_any(py)?),
            ("full_refresh", entry.full_refresh.into_bound_py_any(py)?),
            ("reload", (action == RELOAD_ACTION).into_bound_py_any(py)?),
            ("explicit", explicit.into_bound_py_any(py)?),
        ],
    )
}
