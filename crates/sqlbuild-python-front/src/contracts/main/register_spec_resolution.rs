//! Register the spec resolution functions and classes.

use crate::contracts::_helpers::loader_destination_parts::loader_destination_parts;
use crate::contracts::main::matching_dynamic_families::matching_dynamic_families;
use crate::contracts::main::resolve_effective_adapter_name::resolve_effective_adapter_name;
use crate::contracts::main::resolve_effective_collection_rendering::resolve_effective_collection_rendering;
use crate::contracts::main::resolve_effective_scenario_config::resolve_effective_scenario_config;
use crate::contracts::main::resolve_target_config::resolve_target_config;
use crate::contracts::main::resolve_target_name::resolve_target_name;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the spec resolution functions and classes.
pub fn register_spec_resolution(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(resolve_target_name, module)?,
            wrap_pyfunction!(resolve_target_config, module)?,
            wrap_pyfunction!(resolve_effective_adapter_name, module)?,
            wrap_pyfunction!(resolve_effective_collection_rendering, module)?,
            wrap_pyfunction!(resolve_effective_scenario_config, module)?,
            wrap_pyfunction!(loader_destination_parts, module)?,
            wrap_pyfunction!(matching_dynamic_families, module)?,
        ],
    )?;
    Ok(())
}
