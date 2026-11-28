//! The Python nodes a plan's loads depend on, which run at ingress before them.

use std::collections::BTreeSet;

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// The `python_deps` of every `LoadPlanEntry` in `plan_output`.
pub fn load_python_deps(plan_output: &Bound<'_, PyAny>) -> PyResult<BTreeSet<String>> {
    let mut deps: BTreeSet<String> = BTreeSet::new();
    for entry in native_field(plan_output, "load_entries")?.try_iter()? {
        let names: Vec<String> = native_field(&entry?, "python_deps")?.extract()?;
        deps.extend(names);
    }
    Ok(deps)
}
