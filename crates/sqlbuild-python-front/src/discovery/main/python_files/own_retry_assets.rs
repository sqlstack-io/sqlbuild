//! The assets whose own retry policy replaces their jobs' `[retry]`.

use std::collections::BTreeSet;

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// The `(kind, name)` keys of the discovered assets declared with `retry=`, even a policy of one attempt.
pub fn own_retry_assets(inputs: &Bound<'_, PyAny>) -> PyResult<BTreeSet<(String, String)>> {
    let mut names: BTreeSet<(String, String)> = BTreeSet::new();
    for asset in native_field(inputs, "asset_functions")?.try_iter()? {
        let asset: Bound<'_, PyAny> = asset?;
        if !native_field(&asset, "retry")?.is_none() {
            names.insert(("asset".to_owned(), native_field(&asset, "name")?.extract()?));
        }
    }
    Ok(names)
}
