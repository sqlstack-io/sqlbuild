//! Cross-file validation of one discovery's inputs.

use crate::compile_driver::main::reject_invalid_loaders::reject_invalid_loaders;
use crate::compile_driver::main::reject_invalid_loads::reject_invalid_loads;
use crate::compile_driver::main::reject_invalid_sinks::reject_invalid_sinks;
use crate::compile_driver::main::reject_unknown_job_warehouses::reject_unknown_job_warehouses;
use crate::compile_driver::main::reject_unknown_targets::reject_unknown_targets;
use crate::compile_driver::models::ProjectConfiguration;
use crate::discovery::_helpers::sources::semantic_files::{
    reject_unknown_semantic_references, semantic_declarations,
};
use crate::discovery::main::project::project_facts::project_facts;
use crate::discovery::main::project::validation_error::validation_error;
use crate::discovery::main::sources::orchestration_declarations::orchestration_declarations;
use crate::discovery::models::{NativeModelFile, NodeRow};
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyErr, PyResult, Python};
use pyo3::pyfunction;
use sqlbuild_discovery::project_validation::main::validate_project_inputs::validate_project_inputs;
use sqlbuild_discovery::project_validation::models::ProjectFacts;
use sqlbuild_python_base::records::main::fields::field::field as native_field;

pub(crate) const CSV_MODULE: &str = "csv";

pub(crate) const BUILTINS_MODULE: &str = "builtins";

pub(crate) const PATHLIB_MODULE: &str = "pathlib";

/// The exceptions a CSV dialect may raise, by class name.
pub(crate) const CSV_DIALECT_ERRORS: [&str; 2] = ["TypeError", "ValueError"];

pub(crate) fn raised(result: PyResult<Bound<'_, PyAny>>) -> PyErr {
    match result {
        Ok(error) => PyErr::from_value(error),
        Err(error) => error,
    }
}

/// Raise the first cross-file conflict across the discovered inputs, as Python raises it.
#[pyfunction]
pub(crate) fn validate_discovered_project_inputs(
    py: Python<'_>,
    inputs: Bound<'_, PyAny>,
    nodes: Vec<NodeRow>,
) -> Result<(), PyErr> {
    let mut facts: ProjectFacts = project_facts(py, &inputs, nodes)?;
    let project_dir: Bound<'_, PyAny> = native_field(&inputs, "project_dir")?;
    let inventory = if project_dir.is_none() {
        None
    } else {
        let inventory = orchestration_declarations(&project_dir)?;
        let extra_paths: Vec<String> =
            native_field(&native_field(&inputs, "project_config")?, "extra_paths")?.extract()?;
        let files = semantic_declarations(&project_dir, &extra_paths)?;
        Some((inventory, files))
    };
    if let Some((inventory, _)) = &inventory {
        facts.orchestration = inventory.names();
    }
    validate_project_inputs(&facts).map_err(|failure| validation_error(py, failure))?;
    if let Some((_, files)) = &inventory {
        let model_files: Vec<pyo3::Py<NativeModelFile>> =
            native_field(&inputs, "model_files")?.extract()?;
        reject_unknown_semantic_references(&project_dir, (&model_files, files), &facts)?;
    }
    let inventory = inventory.map(|(inventory, _)| inventory);
    reject_unknown_targets(&inputs, inventory.as_ref())?;
    let Some(inventory) = inventory else {
        return Ok(());
    };
    let config: ProjectConfiguration<'_, '_> = ProjectConfiguration {
        project_dir: &project_dir,
        project_config: &native_field(&inputs, "project_config")?,
        local_config: &native_field(&inputs, "local_config")?,
    };
    reject_unknown_job_warehouses(&config, &inventory)?;
    reject_invalid_loads(&config, &native_field(&inputs, "source_files")?)?;
    reject_invalid_sinks(&config, &native_field(&inputs, "model_files")?)?;
    reject_invalid_loaders(&config, &inputs)
}
