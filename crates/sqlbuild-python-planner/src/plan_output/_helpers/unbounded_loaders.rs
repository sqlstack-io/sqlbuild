//! The loaders a plan's cursor window does not bound.

use std::collections::BTreeSet;

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_base::records::main::fields::field::field as native_field;

use crate::plan_output::constants::CURSOR_WINDOW_FIELDS;

/// Each loader `plan` loads without a cursor column while the run sets a cursor window.
pub(crate) fn unbounded_loaders(plan: &Bound<'_, PyAny>) -> PyResult<BTreeSet<String>> {
    let mut loaders: BTreeSet<String> = BTreeSet::new();
    let overrides: Bound<'_, PyAny> = native_field(plan, "cursor_overrides")?;
    if overrides.is_none() {
        return Ok(loaders);
    }
    let mut windowed: bool = false;
    for name in CURSOR_WINDOW_FIELDS {
        windowed |= !native_field(&overrides, name)?.is_none();
    }
    if !windowed {
        return Ok(loaders);
    }
    for entry in native_field(plan, "source_load_entries")?.try_iter()? {
        let entry: Bound<'_, PyAny> = entry?;
        if native_field(&entry, "cursor_column")?.is_none() {
            loaders.insert(native_field(&entry, "loader")?.extract()?);
        }
    }
    Ok(loaders)
}
