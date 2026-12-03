//! Every target the project and local configs declare.

use std::collections::BTreeSet;

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// Every target name the project config and the local config declare.
pub fn configured_target_names(
    project_config: &Bound<'_, PyAny>,
    local_config: &Bound<'_, PyAny>,
) -> PyResult<BTreeSet<String>> {
    let mut names: BTreeSet<String> = BTreeSet::new();
    for config in [project_config, local_config] {
        for name in native_field(config, "targets")?.try_iter()? {
            names.insert(name?.extract()?);
        }
    }
    Ok(names)
}
