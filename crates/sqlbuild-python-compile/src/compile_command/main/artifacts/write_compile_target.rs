//! Write the planner's compiled output files under `target_dir`.

use crate::compile_command::_helpers::artifacts::target_writer::write_planned_target;
use pyo3::prelude::{Bound, PyAny, PyResult};
use sqlbuild_python_base::python_entry;

/// Write the planner's compiled output files under `target_dir`.
#[python_entry("write_compile_target", keywords = (&["target_dir", "adapter", "plan_output"], &["manifest"]))]
pub fn write_compile_target<'py>(
    target_dir: &Bound<'py, PyAny>,
    adapter: &Bound<'py, PyAny>,
    plan_output: &Bound<'py, PyAny>,
    manifest: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    write_planned_target(target_dir, adapter, plan_output, manifest)
}
