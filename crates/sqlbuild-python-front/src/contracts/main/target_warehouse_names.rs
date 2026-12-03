//! The warehouse names one target defines, across the project and local configs.

use std::collections::BTreeMap;

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_config::command_connection::constants::LOCAL_CONFIG_FILENAME;
use sqlbuild_config::command_connection::types::WarehouseNames;
use sqlbuild_core::constants::PROJECT_CONFIG_FILENAME;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::mapping_get::mapping_get;

/// Each name `[targets.<target_name>.warehouses]` defines, with its warehouse and the file defining it: the local target's names over the project's.
pub fn target_warehouse_names(
    (project_config, local_config): (&Bound<'_, PyAny>, &Bound<'_, PyAny>),
    target_name: &str,
) -> PyResult<WarehouseNames> {
    let mut names: WarehouseNames = BTreeMap::new();
    for (config, file_name) in [
        (project_config, PROJECT_CONFIG_FILENAME),
        (local_config, LOCAL_CONFIG_FILENAME),
    ] {
        let target: Bound<'_, PyAny> = mapping_get(&native_field(config, "targets")?, target_name)?;
        if target.is_none() {
            continue;
        }
        let defined: BTreeMap<String, String> = native_field(&target, "warehouses")?.extract()?;
        names.extend(
            defined
                .into_iter()
                .map(|(name, warehouse)| (name, (warehouse, file_name))),
        );
    }
    Ok(names)
}
