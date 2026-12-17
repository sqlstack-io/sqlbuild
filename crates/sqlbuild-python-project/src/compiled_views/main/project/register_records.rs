//! Register the records functions and classes.

use crate::compiled_views::_helpers::project::records::compiled_project_record;
use crate::compiled_views::_helpers::project::records::with_changes;
use crate::compiled_views::main::project::compiled_audit_record::compiled_audit_record;
use crate::compiled_views::main::project::compiled_function_record::compiled_function_record;
use crate::compiled_views::main::project::compiled_model_record::compiled_model_record;
use crate::compiled_views::main::project::compiled_project_facts::compiled_project_facts;
use crate::compiled_views::main::project::compiled_seed_record::compiled_seed_record;
use crate::compiled_views::main::project::compiled_source_record::compiled_source_record;
use crate::compiled_views::main::project::declaration_rows::declaration_rows;
use crate::compiled_views::main::project::plain_typed_value::plain_typed_value;
use crate::compiled_views::main::project::record_model_analyses::record_model_analyses;
use crate::compiled_views::main::project::with_binding_diagnostics::with_binding_diagnostics;
use crate::compiled_views::main::project::with_type_recovery::with_type_recovery;
use pyo3::prelude::{Bound, PyAny, PyModule, PyModuleMethods, PyResult};
use pyo3::pyfunction;
use pyo3::types::PyDict;
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::types::RecordId;

/// Register the records functions and classes.
pub fn register_records(module: &Bound<'_, PyModule>) -> PyResult<()> {
    for function in [
        wrap_pyfunction!(compiled_model_record, module)?,
        wrap_pyfunction!(compiled_audit_record, module)?,
        wrap_pyfunction!(compiled_function_record, module)?,
        wrap_pyfunction!(compiled_source_record, module)?,
        wrap_pyfunction!(compiled_seed_record, module)?,
        wrap_pyfunction!(compiled_project_record, module)?,
        wrap_pyfunction!(with_binding_diagnostics, module)?,
        wrap_pyfunction!(with_type_recovery, module)?,
        wrap_pyfunction!(project_with_keywords, module)?,
        wrap_pyfunction!(inputs_with_keywords, module)?,
        wrap_pyfunction!(plain_typed_value, module)?,
        wrap_pyfunction!(declaration_rows, module)?,
        wrap_pyfunction!(record_model_analyses, module)?,
        wrap_pyfunction!(compiled_project_facts, module)?,
    ] {
        module.add_function(function)?;
    }
    Ok(())
}

/// The compile inputs with `changes`; a native view shares its owner's model inputs.
#[pyfunction]
#[pyo3(name = "inputs_with", signature = (*, inputs, **changes))]
pub(crate) fn inputs_with_keywords<'py>(
    inputs: &Bound<'py, PyAny>,
    changes: Option<Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    with_changes(inputs, RecordId::CompileProjectInputs, changes)
}

/// The project with `changes`; a native view shares its owner's models.
#[pyfunction]
#[pyo3(name = "project_with", signature = (*, project, **changes))]
pub(crate) fn project_with_keywords<'py>(
    project: &Bound<'py, PyAny>,
    changes: Option<Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    with_changes(project, RecordId::CompiledProject, changes)
}
