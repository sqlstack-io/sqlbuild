//! Register the store keys functions and classes.

use crate::macro_bridge::main::context_store_token::context_store_token;
use crate::macro_bridge::main::macro_store_token::macro_store_token;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::wrap_pyfunction;

/// Digest the whole context a macro may read, or None when a value has no stable text.
#[pyo3::pyfunction]
#[pyo3(name = "context_store_token", signature = (**options))]
fn context_store_token_keywords<'py>(
    py: pyo3::Python<'py>,
    options: Option<pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> pyo3::PyResult<Option<String>> {
    let arguments: sqlbuild_python_base::boundary::models::KeywordArguments<'py> =
        sqlbuild_python_base::boundary::models::KeywordArguments::read(
            py,
            "context_store_token",
            options,
            (&["macro_context", "declarations"], &[]),
        )?;
    context_store_token(
        &arguments.value("macro_context")?,
        &arguments.value("declarations")?,
    )
}

/// Name a macro by its name, file, identity and exact source, or None when it has no key.
#[pyo3::pyfunction]
#[pyo3(name = "macro_store_token", signature = (**options))]
fn macro_store_token_keywords<'py>(
    py: pyo3::Python<'py>,
    options: Option<pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> pyo3::PyResult<Option<String>> {
    let arguments: sqlbuild_python_base::boundary::models::KeywordArguments<'py> =
        sqlbuild_python_base::boundary::models::KeywordArguments::read(
            py,
            "macro_store_token",
            options,
            (&["loaded", "identity"], &[]),
        )?;
    macro_store_token(&arguments.value("loaded")?, &arguments.value("identity")?)
}

/// Register the store keys functions and classes.
pub fn register_store_keys(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(macro_store_token_keywords, module)?)?;
    module.add_function(wrap_pyfunction!(context_store_token_keywords, module)?)
}
