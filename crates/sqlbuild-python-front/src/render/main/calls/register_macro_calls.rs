//! Register the macro calls functions and classes.

use crate::render::_helpers::calls::macro_call_memo::MacroCallMemo;
use crate::render::_helpers::calls::macro_calls::find_macro_call_names;
use crate::render::_helpers::calls::macro_calls::scan_macro_call_sites;
use crate::render::_helpers::calls::macro_calls::splice_macro_calls;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the macro calls functions and classes.
pub fn register_macro_calls(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            scan_macro_call_sites,
            find_macro_call_names,
            splice_macro_calls
        ]
    );
    module.add_class::<MacroCallMemo>()?;
    Ok(())
}
