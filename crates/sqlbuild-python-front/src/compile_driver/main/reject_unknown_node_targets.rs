//! Refuse a Python node or discover function whose `targets` names a target the project does not define.

use std::collections::BTreeSet;

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use sqlbuild_python_base::records::main::construct::new_error::new_error;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::ErrorId;

use crate::compile_driver::constants::TARGET_DECLARING_FUNCTIONS;
use crate::compile_driver::models::ProjectConfiguration;
use crate::contracts::main::configured_target_names::configured_target_names;

/// Reject the first loader, asset, check or discover function in `inputs` whose `targets` lists a name that neither the project nor the local config defines, since a misspelt target would quietly leave the node out everywhere.
pub fn reject_unknown_node_targets(
    config: &ProjectConfiguration<'_, '_>,
    inputs: &Bound<'_, PyAny>,
) -> PyResult<()> {
    let py: Python<'_> = config.project_dir.py();
    let defined: BTreeSet<String> =
        configured_target_names(config.project_config, config.local_config)?;
    for (field, decorator) in TARGET_DECLARING_FUNCTIONS {
        for function in native_field(inputs, field)?.try_iter()? {
            let function: Bound<'_, PyAny> = function?;
            for target in native_field(&function, "targets")?.try_iter()? {
                let target: String = target?.extract()?;
                if defined.contains(&target) {
                    continue;
                }
                let path: String = native_field(&function, "relative_path")?.str()?.extract()?;
                let name: String = native_field(&function, "name")?.extract()?;
                let known: Vec<&str> = defined.iter().map(String::as_str).collect();
                let listed: String = match known.is_empty() {
                    true => "it defines none".to_owned(),
                    false => format!("its targets are {}", known.join(", ")),
                };
                let message: String = format!(
                    "{path}: {decorator} '{name}' lists target '{target}', which the project \
                     doesn't define; {listed}"
                );
                return Err(new_error(
                    py,
                    ErrorId::PythonNodeDiscovery,
                    &message,
                    (None, None),
                ));
            }
        }
    }
    Ok(())
}
