//! Register the first compile functions and classes.

use crate::macro_bridge::_helpers::first_compile::claim_first_compile;
use crate::macro_bridge::main::context_store_token::context_store_token_entry;
use crate::macro_bridge::main::macro_store_token::macro_store_token_entry;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the first compile functions and classes.
pub fn register_first_compile(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(context_store_token_entry, module)?,
            wrap_pyfunction!(macro_store_token_entry, module)?,
            wrap_pyfunction!(claim_first_compile, module)?,
        ],
    )?;
    Ok(())
}
