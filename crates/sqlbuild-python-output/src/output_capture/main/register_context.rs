//! Register the context functions and classes.

use crate::output_capture::_helpers::context::CommandOutputContext;
use crate::output_capture::_helpers::context::OutputNodeScope;
use crate::output_capture::_helpers::context::command_output_context;
use crate::output_capture::_helpers::context::current_output_capture_context;
use crate::output_capture::_helpers::context::output_node_scope;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use sqlbuild_python_base::add_functions;

/// Register the context functions and classes.
pub fn register_context(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<CommandOutputContext>()?;
    module.add_class::<OutputNodeScope>()?;
    add_functions!(
        module,
        [
            output_node_scope,
            command_output_context,
            current_output_capture_context
        ]
    );
    Ok(())
}
