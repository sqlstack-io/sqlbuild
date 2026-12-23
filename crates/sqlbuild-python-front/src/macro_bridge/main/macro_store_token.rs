//! Name a macro by its name, file, identity and exact source, or None when it has no key.

use crate::macro_bridge::_helpers::store_keys::CanonicalTypes;
use crate::macro_bridge::_helpers::store_keys::unstable;
use dagnet_core::json::models::JsonValue;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::types::PyString;
use sqlbuild_cache::macro_store_keys::main::macro_store_token::macro_store_token as macro_key;
use sqlbuild_python_base::frontier::main::emit_error::emit_error;
use sqlbuild_python_base::frontier::main::json_text::json_text;
use sqlbuild_python_base::python_entry;
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// Name a macro by its name, file, identity and exact source, or None when it has no key.
#[python_entry("macro_store_token", keywords = (&["loaded", "identity"], &[]))]
pub fn macro_store_token<'py>(
    loaded: &Bound<'py, PyAny>,
    identity: &Bound<'py, PyAny>,
) -> PyResult<Option<String>> {
    let py: Python<'py> = loaded.py();
    let loaded: Bound<'py, PyAny> = loaded.clone();
    let keyed: PyResult<Option<String>> = (|| {
        let types: CanonicalTypes<'py> = CanonicalTypes::load(py)?;
        let name: JsonValue = json_text(native_field(&loaded, "name")?.cast::<PyString>()?)?;
        let path: JsonValue = json_text(
            native_field(&loaded, "relative_path")?
                .call_method0("as_posix")?
                .cast::<PyString>()?,
        )?;
        let identity: JsonValue = types.canonical(identity, 0)?;
        let raw_source: String = native_field(&loaded, "raw_source")?.extract()?;
        macro_key((name, path), identity, &raw_source).map_err(emit_error)
    })();
    match keyed {
        Err(error) if unstable(py, &error) => Ok(None),
        other => other,
    }
}
