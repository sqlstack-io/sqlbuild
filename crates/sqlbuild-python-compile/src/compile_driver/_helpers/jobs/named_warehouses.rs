//! The plan metadata entries of the warehouses named jobs and models give.

use pyo3::prelude::{Bound, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods};
use sqlbuild_core::cli_text::models::WarehousePlacement;
use sqlbuild_python_project::compiled_project::constants::{
    NAMED_WAREHOUSE_NAME_KEY, NAMED_WAREHOUSE_NOT_APPLIED_KEY, NAMED_WAREHOUSE_WAREHOUSE_KEY,
};

use crate::compile_driver::types::NamedWarehouse;

/// Each job or model with its warehouse name and the warehouse it runs on, `None` with the reason when the name is not applied.
pub(crate) fn named_warehouses_metadata<'py, 'a>(
    py: Python<'py>,
    owners: impl IntoIterator<Item = (&'a str, &'a NamedWarehouse)>,
) -> PyResult<Bound<'py, PyDict>> {
    let entries: Bound<'py, PyDict> = PyDict::new(py);
    for (owner, (name, placement)) in owners {
        let entry: Bound<'py, PyDict> = PyDict::new(py);
        entry.set_item(NAMED_WAREHOUSE_NAME_KEY, name)?;
        entry.set_item(NAMED_WAREHOUSE_WAREHOUSE_KEY, placement.applied())?;
        if let WarehousePlacement::NotApplied(reason) = placement {
            entry.set_item(NAMED_WAREHOUSE_NOT_APPLIED_KEY, reason)?;
        }
        entries.set_item(owner, entry)?;
    }
    Ok(entries)
}
