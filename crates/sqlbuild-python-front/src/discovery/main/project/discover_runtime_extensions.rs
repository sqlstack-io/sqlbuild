//! Discover command sinks and decide whether a compile needs Python for delivery.

use pyo3::IntoPyObjectExt;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_host::entries::models::UserCodeHost;
use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::boundary::main::within::within;
use sqlbuild_python_base::build_progress::main::progress::machine_output_mode::machine_output_mode;
use sqlbuild_python_base::cli::main::withhold_launch_record::withhold_launch_record;
use sqlbuild_python_base::native_host::main::host_entry::host_entry;
use sqlbuild_python_base::native_host::main::redirect_stdout_to_stderr::redirect_stdout_to_stderr;

/// Sink delivery and provider lifecycle work must run even on an unchanged compile.
pub fn discover_runtime_extensions<'py>(
    args: &Bound<'py, PyAny>,
    project_dir: &Bound<'py, PyAny>,
    compiling: bool,
) -> PyResult<Bound<'py, PyAny>> {
    let py = args.py();
    let discover = || {
        call_with(
            &host_entry(py, UserCodeHost::DiscoverRuntimeExtensions)?,
            &[
                ("project_dir", project_dir.clone()),
                ("compiling", compiling.into_bound_py_any(py)?),
            ],
        )
    };
    let result = if machine_output_mode(args)? {
        within(&redirect_stdout_to_stderr(py)?, |_| discover())?
    } else {
        discover()?
    };
    if result.get_item(1)?.is_truthy()? {
        withhold_launch_record(py)?;
    }
    result.get_item(0)
}
