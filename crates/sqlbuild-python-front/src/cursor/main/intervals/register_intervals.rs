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
use sqlbuild_python_base::add_functions;

/// Register the intervals functions and classes.
pub fn register_intervals(module: &Bound<'_, PyModule>) -> PyResult<()> {
    add_functions!(
        module,
        [
            interval_validation,
            partition,
            clamp_intervals,
            merge_intervals,
            merge_raw_intervals,
            split,
            cap_start,
            cap_end
        ]
    );
    Ok(())
}
