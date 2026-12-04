//! The warehouses named jobs and models give a plan, as its metadata records them.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::{PyDict, PyDictMethods};
use sqlbuild_core::cli_text::models::{NamedWarehouseText, WarehousePlacement};
use sqlbuild_python_base::records::main::fields::mapping_get::mapping_get;

use crate::compiled_project::constants::{
    NAMED_WAREHOUSE_NAME_KEY, NAMED_WAREHOUSE_NOT_APPLIED_KEY, NAMED_WAREHOUSE_WAREHOUSE_KEY,
};

/// Each job or model under `key` (such as `job_warehouses`) of the plan `metadata`: the warehouse name it gives, and the warehouse it runs on or why the name is not applied.
pub fn named_warehouses(
    metadata: &Bound<'_, PyAny>,
    key: &str,
) -> PyResult<Vec<NamedWarehouseText>> {
    let value: Bound<'_, PyAny> = mapping_get(metadata, key)?;
    let Ok(owners) = value.cast::<PyDict>() else {
        return Ok(Vec::new());
    };
    owners
        .iter()
        .map(|(owner, entry)| {
            let warehouse: Option<String> =
                mapping_get(&entry, NAMED_WAREHOUSE_WAREHOUSE_KEY)?.extract()?;
            let placement: WarehousePlacement = match warehouse {
                Some(warehouse) => WarehousePlacement::Applied(warehouse),
                None => WarehousePlacement::NotApplied(
                    mapping_get(&entry, NAMED_WAREHOUSE_NOT_APPLIED_KEY)?.extract()?,
                ),
            };
            Ok(NamedWarehouseText {
                owner: owner.extract()?,
                name: mapping_get(&entry, NAMED_WAREHOUSE_NAME_KEY)?.extract()?,
                placement,
            })
        })
        .collect()
}
