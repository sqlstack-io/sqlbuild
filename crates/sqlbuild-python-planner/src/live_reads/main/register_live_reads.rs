//! Register the live warehouse reads.

use crate::live_reads::main::_live_reads::live_reads;
use crate::planner_warehouse::models::PlannerReads;
use pyo3::prelude::{Bound, PyModule, PyModuleMethods, PyResult};
use sqlbuild_python_base::add_functions;

pub fn register_live_reads(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<PlannerReads>()?;
    add_functions!(module, [live_reads]);
    Ok(())
}
