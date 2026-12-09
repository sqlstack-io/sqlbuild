//! Each audit spec's `(definition name, its list of key columns)`.

use crate::compiled_views::_helpers::compiled_models::relation_keys::KEY_AUDIT_COLUMNS_ARGUMENT;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::{PyDict, PyDictMethods};
use sqlbuild_model_config::header_metadata::constants::UNIQUE_AUDIT_NAME;
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// Each audit spec's `(definition name, the columns a built-in `unique` lists, else empty)`.
pub fn audit_key_rows(audits: &Bound<'_, PyAny>) -> PyResult<Vec<(String, Vec<String>)>> {
    let mut rows: Vec<(String, Vec<String>)> = Vec::new();
    for audit in audits.try_iter()? {
        let audit: Bound<'_, PyAny> = audit?;
        let definition: String = native_field(&audit, "definition_name")?.extract()?;
        let columns: Vec<String> = match native_field(&audit, "arguments")?
            .cast::<PyDict>()?
            .get_item(KEY_AUDIT_COLUMNS_ARGUMENT)?
        {
            Some(value) if definition == UNIQUE_AUDIT_NAME => value.extract()?,
            _ => Vec::new(),
        };
        rows.push((definition, columns));
    }
    Ok(rows)
}
