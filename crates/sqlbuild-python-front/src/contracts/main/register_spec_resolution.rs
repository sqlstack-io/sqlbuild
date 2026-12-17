//! Register the spec resolution functions and classes.

use crate::contracts::_helpers::loader_destination_parts::loader_destination_parts;
use crate::contracts::main::matching_dynamic_families::matching_dynamic_families;
use crate::contracts::main::resolve_effective_adapter_name::resolve_effective_adapter_name;
use crate::contracts::main::resolve_effective_collection_rendering::resolve_effective_collection_rendering;
use crate::contracts::main::resolve_effective_scenario_config::resolve_effective_scenario_config;
use crate::contracts::main::resolve_target_config::resolve_target_config;
use crate::contracts::main::resolve_target_name::resolve_target_name;
use pyo3::prelude::{Bound, PyModule, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the spec resolution functions and classes.
pub fn register_spec_resolution(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            resolve_target_name,
            resolve_target_config,
            resolve_effective_adapter_name,
            resolve_effective_collection_rendering,
            resolve_effective_scenario_config,
            loader_destination_parts,
            matching_dynamic_families
        ]
    );
    Ok(())
}
