//! Install Dagnet's bindings on the host's extension module.

use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use pyo3::wrap_pyfunction;

use crate::runtime::_helpers::authoring::{declaration_site, retry_delay_seconds};
use crate::runtime::_helpers::text::chunk_command_output_text;

/// Share the host's Python module without loading a second copy of the runtime.
pub fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(declaration_site, module)?)?;
    module.add_function(wrap_pyfunction!(retry_delay_seconds, module)?)?;
    module.add_function(wrap_pyfunction!(chunk_command_output_text, module)?)
}
