//! `exit_past_running_thread`: end the process at once while a native thread that calls into Python still runs.

use pyo3::prelude::{PyAnyMethods, PyResult, Python};

use crate::boundary::main::imported::imported;
use crate::native_host::_helpers::host;

/// `code`, unless `running`: interpreter shutdown would abort the process when that thread next calls into Python, so run the exit hooks, flush and end the process with `code` instead.
pub fn exit_past_running_thread(py: Python<'_>, running: bool, code: i64) -> PyResult<i64> {
    if running {
        imported(py, "atexit", "_run_exitfuncs")?.call0()?;
        host::flush_console(py, "stdout")?;
        host::flush_console(py, "stderr")?;
        imported(py, "os", "_exit")?.call1((code,))?;
    }
    Ok(code)
}
