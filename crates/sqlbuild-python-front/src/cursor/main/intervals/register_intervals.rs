//! Register the intervals functions and classes.

use crate::cursor::_helpers::intervals::cap_end;
use crate::cursor::_helpers::intervals::cap_start;
use crate::cursor::_helpers::intervals::clamp_intervals;
use crate::cursor::_helpers::intervals::merge_intervals;
use crate::cursor::_helpers::intervals::merge_raw_intervals;
use crate::cursor::_helpers::intervals::split;
use crate::cursor::main::intervals::interval_validation::interval_validation;
use crate::cursor::main::intervals::partition::partition;
use pyo3::prelude::{Bound, PyModule, PyResult};
use pyo3::wrap_pyfunction;
use sqlbuild_python_base::records::main::registry::add_functions::add_functions;

/// Register the intervals functions and classes.
pub fn register_intervals(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions(
        module,
        [
            wrap_pyfunction!(interval_validation, module)?,
            wrap_pyfunction!(partition, module)?,
            wrap_pyfunction!(clamp_intervals, module)?,
            wrap_pyfunction!(merge_intervals, module)?,
            wrap_pyfunction!(merge_raw_intervals, module)?,
            wrap_pyfunction!(split, module)?,
            wrap_pyfunction!(cap_start, module)?,
            wrap_pyfunction!(cap_end, module)?,
        ],
    )?;
    Ok(())
}
