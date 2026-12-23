//! Which nodes a plan's cursor window bounds.

use std::collections::BTreeSet;

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, PyStringMethods};
use sqlbuild_python_base::records::main::fields::field::field as native_field;

use crate::plan_output::constants::{
    CURSOR_ENTRY_FIELDS, CURSOR_WINDOW_FIELDS, LOAD_ENTRIES, LOADER_ENTRIES, PYTHON_WINDOW_KIND,
    SINK_ENTRIES,
};

/// Whether the run `plan` belongs to sets a cursor window.
fn windowed(plan: &Bound<'_, PyAny>) -> PyResult<bool> {
    let overrides: Bound<'_, PyAny> = native_field(plan, "cursor_overrides")?;
    if overrides.is_none() {
        return Ok(false);
    }
    for name in CURSOR_WINDOW_FIELDS {
        if !native_field(&overrides, name)?.is_none() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// How the cursor window of the run `plan` belongs to meets its nodes: each loader it loads without a cursor column, and whether a selected model or loader, a planned load that sets a cursor column, or a delivering cursor delete_insert sink takes the window; `None` when the run sets no window.
pub(crate) fn window_use(plan: &Bound<'_, PyAny>) -> PyResult<Option<(BTreeSet<String>, bool)>> {
    if !windowed(plan)? {
        return Ok(None);
    }
    let selected: Bound<'_, PyAny> = native_field(plan, "selected_keys")?;
    let (mut unbounded, mut used): (BTreeSet<String>, bool) = (BTreeSet::new(), false);
    for entries in CURSOR_ENTRY_FIELDS {
        for entry in native_field(plan, entries)?.try_iter()? {
            let entry: Bound<'_, PyAny> = entry?;
            if !native_field(&entry, "cursor_column")?.is_none() {
                used |= selected.contains(native_field(&entry, "key")?)?;
            } else if entries == LOADER_ENTRIES {
                unbounded.insert(native_field(&entry, "loader")?.extract()?);
            }
        }
    }
    for entry in native_field(plan, LOAD_ENTRIES)?.try_iter()? {
        used |= native_field(&entry?, "cursor")?.extract::<bool>()?;
    }
    for entry in native_field(plan, SINK_ENTRIES)?.try_iter()? {
        let entry: Bound<'_, PyAny> = entry?;
        used |= native_field(&entry, "reason")?.is_none()
            && native_field(&entry, "windowed")?.extract::<bool>()?;
    }
    Ok(Some((unbounded, used)))
}

/// Whether the build `pipeline` plans a Python asset that runs on its target, which can read the cursor window at run time; nothing in its definition shows whether it does.
pub(crate) fn python_window_use(pipeline: &Bound<'_, PyAny>) -> PyResult<bool> {
    for entry in native_field(pipeline, "python_plan_entries")?.try_iter()? {
        let entry: Bound<'_, PyAny> = entry?;
        if native_field(&entry, "kind")?.str()?.to_cow()? == PYTHON_WINDOW_KIND
            && native_field(&entry, "skip_reason")?.is_none()
        {
            return Ok(true);
        }
    }
    Ok(false)
}
