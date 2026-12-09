//! Each audit spec's `(definition name, the key columns it names)`.

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::{PyDict, PyDictMethods};
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_front::model_config::main::headers::key_audit_columns::key_audit_columns;

/// Each audit spec's `(definition name, the key columns it names)`.
pub fn audit_key_rows(audits: &Bound<'_, PyAny>) -> PyResult<Vec<(String, Vec<String>)>> {
    let mut rows: Vec<(String, Vec<String>)> = Vec::new();
    for audit in audits.try_iter()? {
        let audit: Bound<'_, PyAny> = audit?;
        let definition: String = native_field(&audit, "definition_name")?.extract()?;
        let arguments: Bound<'_, PyAny> = native_field(&audit, "arguments")?;
        let arguments: &Bound<'_, PyDict> = arguments.cast::<PyDict>()?;
        let columns: Vec<String> = key_audit_columns(
            &definition,
            (
                arguments.get_item("columns")?,
                arguments.get_item("column")?,
            ),
        )?;
        rows.push((definition, columns));
    }
    Ok(rows)
}
