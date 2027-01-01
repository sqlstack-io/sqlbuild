//! Raise when two models, snapshots or seeds write one relation on any target of the project.

use crate::compile_attachment::main::resolved_target::resolved_target;
use crate::compile_driver::_helpers::setup::targets::planner_error;
use crate::compile_driver::_helpers::stages::deferral::{DeferredNaming, deferred_location};
use pyo3::IntoPyObjectExt;
use pyo3::exceptions::PyException;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyString, PyStringMethods};
use sqlbuild_analysis::assembly::target_checks::constants::DUPLICATE_RELATION_CODE;
use sqlbuild_analysis::assembly::target_checks::errors::TargetError;
use sqlbuild_analysis::assembly::target_checks::main::first_duplicate_relation::first_duplicate_relation;
use sqlbuild_analysis::assembly::target_checks::main::target_error_message::target_error_message;
use sqlbuild_analysis::assembly::target_checks::models::{
    CaseCollision, DuplicateRelation, WrittenRelation,
};
use sqlbuild_python_base::boundary::main::optional_text::optional_text;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::mapping_get::mapping_get;
use sqlbuild_python_front::compile_attachment::main::build_effective_runtime_config::build_effective_runtime_config;
use sqlbuild_python_project::compiled_views::main::compiled_models::config_values::config_values;
use std::collections::HashMap;

/// Each written resource kind, its project attribute and whether it can be disabled.
const WRITTEN_RESOURCES: [(&str, &str, bool); 2] =
    [("model", "models", true), ("seed", "seeds", false)];
/// The start of a template deferral leaves as written, such as `${CTX:model.schema}`.
const TEMPLATE_OPEN: &str = "${";
/// The context value that names the run's target, which gives a model other names per target.
const RUN_TARGET_CONTEXT: &str = "run.target";
/// The discovered inputs, besides model headers, whose authored text can name a relation.
const AUTHORED_INPUTS: [&str; 3] = ["project_config", "local_config", "seed_files"];

/// A written resource as messages name it, such as `model 'orders'`, and its compiled destination.
type WrittenResource<'py> = (String, Bound<'py, PyAny>);

/// The selected target's effective vars and `env_file`, which name its resources' relations.
type SelectedInputs<'a, 'py> = (&'a Bound<'py, PyAny>, &'a Bound<'py, PyAny>);

/// The adapter's default schema and database and its `render_qualified_name`.
type AdapterNaming<'py> = (Bound<'py, PyAny>, Bound<'py, PyAny>, Bound<'py, PyAny>);

/// Raise when two resources of `project` write one relation on its target or any other target.
pub(crate) fn duplicate_relations<'py>(
    (discovered, cli_vars): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    project: &Bound<'py, PyAny>,
    adapter: AdapterNaming<'py>,
) -> PyResult<()> {
    let py: Python<'_> = project.py();
    let dialect: Option<String> = native_field(project, "sql_analysis_dialect")?.extract()?;
    let selected: Option<String> = optional_text(&native_field(project, "effective_target_name")?)?;
    let resources: Vec<WrittenResource<'_>> = written_resources(project)?;
    let mut relations: Vec<WrittenRelation> = Vec::new();
    for (resource, destination) in &resources {
        relations.push(WrittenRelation {
            resource: resource.clone(),
            relation: relation_name(destination)?,
        });
    }
    duplicate_relation(py, dialect.as_deref(), selected.clone(), &relations)?;
    let targets: Vec<String> = other_targets(discovered, selected.as_deref())?;
    if targets.is_empty() || reads_run_target(discovered)? {
        return Ok(());
    }
    let selected_vars: Bound<'py, PyAny> = native_field(project, "effective_vars")?;
    let selected_env_file: Bound<'py, PyAny> = match &selected {
        Some(name) => native_field(
            &resolved_target(discovered, &PyString::new(py, name).into_any())?.1,
            "env_file",
        )?,
        None => py.None().into_bound(py),
    };
    for target in targets {
        let Some(relations) = target_relations(
            (discovered, cli_vars, (&selected_vars, &selected_env_file)),
            &adapter,
            &resources,
            &target,
        )?
        else {
            continue;
        };
        duplicate_relation(py, dialect.as_deref(), Some(target), &relations)?;
    }
    Ok(())
}

/// Whether any authored config can read the run's target, so names may differ by target.
fn reads_run_target(discovered: &Bound<'_, PyAny>) -> PyResult<bool> {
    for attribute in AUTHORED_INPUTS {
        let value: Bound<'_, PyAny> = native_field(discovered, attribute)?;
        if value.repr()?.to_cow()?.contains(RUN_TARGET_CONTEXT) {
            return Ok(true);
        }
    }
    for model_file in native_field(discovered, "model_files")?.try_iter()? {
        let header: Bound<'_, PyAny> = native_field(&model_file?, "header_values")?;
        if header.repr()?.to_cow()?.contains(RUN_TARGET_CONTEXT) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether `model` is disabled, which a build skips instead of writing.
fn disabled(model: &Bound<'_, PyAny>) -> PyResult<bool> {
    let values: Bound<'_, PyAny> = config_values(model)?;
    let enabled: Bound<'_, PyAny> = mapping_get(&values, "enabled")?;
    Ok(enabled.is_instance_of::<pyo3::types::PyBool>() && !enabled.is_truthy()?)
}

/// Raise for the first two of `relations` that name one relation on `target`.
fn duplicate_relation(
    py: Python<'_>,
    dialect: Option<&str>,
    target: Option<String>,
    relations: &[WrittenRelation],
) -> PyResult<()> {
    let Some(clash) = first_duplicate_relation(dialect, relations) else {
        return Ok(());
    };
    let error: TargetError = match clash.case_only {
        true => TargetError::CaseCollision(CaseCollision {
            target,
            first: clash.first.clone(),
            second: clash.second.clone(),
        }),
        false => TargetError::DuplicateRelation(DuplicateRelation {
            target,
            relation: clash.first.relation.clone(),
            first: clash.first.resource.clone(),
            second: clash.second.resource.clone(),
        }),
    };
    Err(planner_error(
        py,
        target_error_message(&error),
        DUPLICATE_RELATION_CODE,
        None,
    ))
}

/// Each model and seed of `project` once, by kind and name, with its compiled destination.
pub(crate) fn written_resources<'py>(
    project: &Bound<'py, PyAny>,
) -> PyResult<Vec<WrittenResource<'py>>> {
    let mut written: Vec<WrittenResource<'py>> = Vec::new();
    let mut positions: HashMap<String, usize> = HashMap::new();
    for (kind, attribute, can_disable) in WRITTEN_RESOURCES {
        for resource in native_field(project, attribute)?.try_iter()? {
            let resource: Bound<'py, PyAny> = resource?;
            if can_disable && disabled(&resource)? {
                continue;
            }
            let label: String = format!(
                "{kind} '{}'",
                native_field(&resource, "name")?.str()?.to_cow()?
            );
            let destination: Bound<'py, PyAny> = native_field(&resource, "destination")?;
            match positions.get(&label) {
                Some(position) => written[*position].1 = destination,
                None => {
                    positions.insert(label.clone(), written.len());
                    written.push((label, destination));
                }
            }
        }
    }
    Ok(written)
}

/// The rendered qualified name of `location`, else its dotted parts.
fn relation_name(location: &Bound<'_, PyAny>) -> PyResult<String> {
    if let Some(qualified) = optional_text(&native_field(location, "qualified_name")?)? {
        return Ok(qualified);
    }
    let mut parts: Vec<String> = Vec::new();
    for part in ["database", "schema", "name"] {
        if let Some(text) = optional_text(&native_field(location, part)?)? {
            parts.push(text);
        }
    }
    Ok(parts.join("."))
}

/// The project's named targets other than `selected`, sorted.
fn other_targets(discovered: &Bound<'_, PyAny>, selected: Option<&str>) -> PyResult<Vec<String>> {
    let mut targets: Vec<String> = Vec::new();
    for config in ["project_config", "local_config"] {
        for name in native_field(&native_field(discovered, config)?, "targets")?.try_iter()? {
            let name: String = name?.extract()?;
            if Some(name.as_str()) != selected && !targets.contains(&name) {
                targets.push(name);
            }
        }
    }
    targets.sort();
    Ok(targets)
}

/// Where `target` writes `resources` under the selected target's names; `None` when they may differ.
fn target_relations<'py>(
    (discovered, cli_vars, selected): (
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
        SelectedInputs<'_, 'py>,
    ),
    adapter: &AdapterNaming<'py>,
    resources: &[WrittenResource<'py>],
    target: &str,
) -> PyResult<Option<Vec<WrittenRelation>>> {
    let py: Python<'_> = discovered.py();
    let resolved: PyResult<Option<Vec<WrittenRelation>>> = (|| {
        let name: Bound<'_, PyAny> = PyString::new(py, target).into_any();
        let (_, target_config) = resolved_target(discovered, &name)?;
        if !native_field(&target_config, "env_file")?.eq(selected.1)? {
            return Ok(None);
        }
        let runtime: Bound<'_, PyAny> = build_effective_runtime_config(
            discovered,
            Some(name),
            Some(cli_vars.clone()).filter(|vars| !vars.is_none()),
        )?
        .into_bound_py_any(py)?;
        let effective_vars: Bound<'_, PyAny> = runtime.get_item(1)?;
        if !effective_vars.eq(selected.0)? {
            return Ok(None);
        }
        let naming: DeferredNaming<'_> = DeferredNaming {
            target_config,
            effective_vars,
            default_schema: adapter.0.clone(),
            default_database: adapter.1.clone(),
            render_qualified_name: adapter.2.clone(),
        };
        let mut relations: Vec<WrittenRelation> = Vec::new();
        for (resource, destination) in resources {
            let relation: String = relation_name(&deferred_location(destination, &naming)?)?;
            if relation.contains(TEMPLATE_OPEN) {
                return Ok(None);
            }
            relations.push(WrittenRelation {
                resource: resource.clone(),
                relation,
            });
        }
        Ok(Some(relations))
    })();
    match resolved {
        Err(error) if error.is_instance_of::<PyException>(py) => Ok(None),
        other => other,
    }
}
