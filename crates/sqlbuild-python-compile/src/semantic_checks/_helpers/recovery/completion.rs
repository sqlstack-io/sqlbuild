//! Native diagnostic recovery, explanations and opt-out rejection after the metadata checks.

use pyo3::IntoPyObjectExt;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::{PyDict, PyString, PyTuple};
use sqlbuild_analysis::semantic_checks::main::complete_semantic_diagnostics::complete_semantic_diagnostics;
use sqlbuild_analysis::semantic_checks::models::{
    CompletedDiagnostic, CompletionModel, CompletionRequest, SemanticDiagnostic, SemanticLocation,
};
use sqlbuild_python_base::records::types::RecordId;

use crate::semantic_checks::_helpers::recovery::failures::semantic_error;
use crate::semantic_checks::_helpers::recovery::type_recovery::StageShared;
use crate::semantic_checks::_helpers::recovery::type_recovery::diagnostic_ids;
use crate::semantic_checks::_helpers::recovery::type_recovery::id_of;
use crate::semantic_checks::_helpers::recovery::type_recovery::items;
use crate::semantic_checks::_helpers::recovery::type_recovery::lineage_outputs;
use crate::semantic_checks::_helpers::session::metadata::ShapeRows;
use crate::semantic_checks::_helpers::session::metadata::shape_rows;
use crate::semantic_checks::_helpers::session::session_facts::column_names;
use crate::semantic_checks::_helpers::session::session_facts::session_model_facts;
use crate::semantic_checks::_helpers::session::stage_objects::StageClasses;
use sqlbuild_python_base::boundary::main::compiler_error::compiler_error;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::types::CompilerDetach;
use sqlbuild_python_project::compiled_views::main::compiled_models::inferred_names::inferred_names;
use sqlbuild_python_project::compiled_views::main::compiled_models::lineage_inputs::lineage_inputs;
use sqlbuild_python_project::compiled_views::main::project::record_with::record_with;
use sqlbuild_python_project::compiled_views::main::project::with_binding_diagnostics::with_binding_diagnostics;
use sqlbuild_python_project::compiled_views::types::LineageInput;
use sqlbuild_python_project::semantic_shapes::main::project_shapes::project_shapes;

const RECOVERED_CODE: &str = "B002";

/// The recovered, explained and opt-out-checked project; a native internal failure raises.
pub(crate) fn completed_diagnostics<'py>(
    classes: &StageClasses<'py>,
    project: &Bound<'py, PyAny>,
    shared: &StageShared<'_>,
) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = classes.py();
    let models: Vec<Bound<'py, PyAny>> = items(&native_field(project, "models")?)?;
    let diagnostics: Vec<Bound<'py, PyAny>> = items(&native_field(project, "diagnostics")?)?;
    // An unnecessary opt-out can itself produce a diagnostic on an otherwise clean project.
    if diagnostics.is_empty() {
        let mut rejected = false;
        for model in &models {
            if !native_field(model, "rejected_sql_analysis_opt_out")?.is_none() {
                rejected = true;
                break;
            }
        }
        if !rejected {
            return Ok(project.clone());
        }
    }
    let ids: Bound<'py, PyDict> = diagnostic_ids(project, &models)?;
    let mut recovers: bool = false;
    for item in &diagnostics {
        if native_field(item, "code")?.eq(RECOVERED_CODE)? {
            recovers = true;
            break;
        }
    }
    let shapes: ShapeRows = if diagnostics.is_empty() {
        Vec::new()
    } else {
        shape_rows(project_shapes(project, None)?.as_any())?
    };
    let mut semantic: Vec<SemanticDiagnostic> = Vec::with_capacity(diagnostics.len());
    for item in &diagnostics {
        semantic.push(semantic_diagnostic(item, &ids)?);
    }
    let mut completion_models: Vec<CompletionModel> = Vec::with_capacity(models.len());
    for model in &models {
        completion_models.push(completion_model(model, recovers, shared)?);
    }
    let request = CompletionRequest {
        dialect: native_field(project, "sql_analysis_dialect")?.extract()?,
        diagnostics: semantic,
        models: completion_models,
        shapes,
    };
    let (completed, model_bindings, order) = py
        .compiler_detach(|| Ok(complete_semantic_diagnostics(&request, shared.catalog)))
        .map_err(compiler_error)?
        .map_err(|failure| semantic_error(&failure))?
        .into_parts();
    let mut rebuilt: Vec<Bound<'py, PyAny>> = Vec::with_capacity(completed.len());
    for row in completed {
        let original: Bound<'py, PyAny> = diagnostics[row.source].clone();
        rebuilt.push(completed_diagnostic(classes, original, row)?);
    }
    let models_value: Bound<'py, PyAny> = match model_bindings {
        None => native_field(project, "models")?,
        Some(model_bindings) => {
            let mut updated: Vec<Bound<'py, PyAny>> = Vec::with_capacity(models.len());
            for (model, positions) in models.iter().zip(model_bindings) {
                let selected: Vec<Bound<'py, PyAny>> = positions
                    .into_iter()
                    .map(|position| rebuilt[position].clone())
                    .collect();
                updated.push(with_binding_diagnostics(
                    model,
                    &PyTuple::new(py, selected)?.into_any(),
                )?);
            }
            PyTuple::new(py, updated)?.into_any()
        }
    };
    let mut ordered: Vec<Bound<'py, PyAny>> = Vec::with_capacity(order.len());
    for entry in order {
        let (position, opt_out) = entry.into_parts();
        if let Some(position) = position {
            ordered.push(rebuilt[position].clone());
        } else if let Some(opt_out) = opt_out {
            let model: &Bound<'py, PyAny> = &models[opt_out.model];
            let notes: Bound<'py, PyAny> = PyTuple::new(py, [opt_out.note])?.into_any();
            ordered.push(classes.call(
                &classes.diagnostic,
                &[
                    ("phase", &classes.compile_phase),
                    ("severity", &classes.error),
                    ("code", &classes.opt_out_code),
                    ("message", &PyString::new(py, &opt_out.message).into_any()),
                    ("resource_type", &classes.model_resource),
                    ("resource_name", &native_field(model, "name")?),
                    (
                        "location",
                        &native_field(model, "rejected_sql_analysis_opt_out")?,
                    ),
                    ("notes", &notes),
                    ("help", &PyString::new(py, &opt_out.help).into_any()),
                ],
            )?);
        }
    }
    record_with(
        project,
        RecordId::CompiledProject,
        &[
            ("models", models_value),
            ("diagnostics", PyTuple::new(py, ordered)?.into_any()),
        ],
    )
}

fn optional_location(location: &Bound<'_, PyAny>) -> PyResult<Option<SemanticLocation>> {
    if location.is_none() {
        return Ok(None);
    }
    Ok(Some(SemanticLocation {
        line: native_field(location, "line")?.extract()?,
        column: native_field(location, "column")?.extract()?,
        end_line: native_field(location, "end_line")?.extract()?,
        end_column: native_field(location, "end_column")?.extract()?,
    }))
}

fn semantic_diagnostic(
    item: &Bound<'_, PyAny>,
    ids: &Bound<'_, PyDict>,
) -> PyResult<SemanticDiagnostic> {
    let resource_type: Bound<'_, PyAny> = native_field(item, "resource_type")?;
    Ok(SemanticDiagnostic {
        id: id_of(ids, item)?,
        code: native_field(item, "code")?.extract()?,
        message: native_field(item, "message")?.extract()?,
        resource_type: if resource_type.is_none() {
            None
        } else {
            Some(resource_type.str()?.extract()?)
        },
        resource_name: native_field(item, "resource_name")?.extract()?,
        line: native_field(item, "line")?.extract()?,
        column: native_field(item, "column")?.extract()?,
        location: optional_location(&native_field(item, "location")?)?,
        help: native_field(item, "help")?.extract()?,
        notes: items(&native_field(item, "notes")?)?
            .iter()
            .map(PyAnyMethods::extract)
            .collect::<PyResult<_>>()?,
    })
}

fn completion_model(
    model: &Bound<'_, PyAny>,
    recovers: bool,
    shared: &StageShared<'_>,
) -> PyResult<CompletionModel> {
    let name: String = native_field(model, "name")?.extract()?;
    let from_session: bool = shared.session_models.contains(&name);
    let inferred_columns: Vec<String> = if from_session {
        column_names(session_model_facts(shared.session, &name).map_err(compiler_error)?)
            .unwrap_or_default()
    } else {
        inferred_names(model)?.unwrap_or_default()
    };
    let lineage: Vec<LineageInput> = if !recovers {
        Vec::new()
    } else if from_session {
        session_model_facts(shared.session, &name)
            .map_err(compiler_error)?
            .lineage
            .clone()
    } else {
        lineage_inputs(model)?
    };
    let opt_out: Bound<'_, PyAny> = native_field(model, "rejected_sql_analysis_opt_out")?;
    let mut binding_codes: Vec<String> = Vec::new();
    for item in native_field(model, "binding_diagnostics")?.try_iter()? {
        binding_codes.push(native_field(&item?, "code")?.extract()?);
    }
    Ok(CompletionModel {
        name,
        query_sql: native_field(model, "query_sql")?.extract()?,
        authored_sql: native_field(model, "authored_sql")?.extract()?,
        inferred_columns,
        lineage: lineage_outputs(lineage),
        binding_codes,
        rejected_opt_out_file: if opt_out.is_none() {
            None
        } else {
            Some(native_field(&native_field(&opt_out, "path")?, "name")?.extract()?)
        },
    })
}

fn completed_diagnostic<'py>(
    classes: &StageClasses<'py>,
    original: Bound<'py, PyAny>,
    row: CompletedDiagnostic,
) -> PyResult<Bound<'py, PyAny>> {
    if !row.changed {
        return Ok(original);
    }
    let py: Python<'py> = classes.py();
    let mut current: Bound<'py, PyAny> = native_field(&original, "location")?;
    if let (Some(existing), Some(location)) = (optional_location(&current)?, row.location.as_ref())
        && (
            existing.line,
            existing.column,
            existing.end_line,
            existing.end_column,
        ) != (
            location.line,
            location.column,
            location.end_line,
            location.end_column,
        )
    {
        current = classes.replaced(
            &current,
            &[
                ("line", &location.line.into_bound_py_any(py)?),
                ("column", &location.column.into_bound_py_any(py)?),
                ("end_line", &location.end_line.into_bound_py_any(py)?),
                ("end_column", &location.end_column.into_bound_py_any(py)?),
            ],
        )?;
    }
    classes.replaced(
        &original,
        &[
            ("message", &PyString::new(py, &row.message).into_any()),
            ("help", &row.help.into_bound_py_any(py)?),
            ("notes", &PyTuple::new(py, row.notes)?.into_any()),
            ("location", &current),
            ("line", &row.line.into_bound_py_any(py)?),
            ("column", &row.column.into_bound_py_any(py)?),
        ],
    )
}
