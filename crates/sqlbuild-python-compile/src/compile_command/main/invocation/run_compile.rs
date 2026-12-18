//! Run one compile command request, replaying the previous compile when nothing changed.

use crate::compile_command::_helpers::invocation::full_compile_notice::{
    announce, clear, edited_files, settle,
};
use crate::compile_command::_helpers::invocation::reuse_attempt::HIT;
use crate::compile_command::_helpers::invocation::reuse_attempt::MISS;
use crate::compile_command::_helpers::invocation::reuse_attempt::attempt_compile_reuse;
use crate::compile_command::_helpers::invocation::reuse_attempt::compiled_with_delta;
use crate::compile_command::_helpers::invocation::reuse_attempt::outcome;
use crate::compile_command::_helpers::invocation::reuse_attempt::reuse_request;
use crate::compile_delta::main::driver::delta_enabled::delta_enabled;
use crate::compile_delta::main::verify::disarm::disarm;
use crate::compile_driver::main::stages::run_compile_command::run_compile_command;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::pyfunction;
use sqlbuild_core::full_compile::constants::{DELTA_OFF, OUTPUT_UNREADABLE, REUSE_OFF};
use sqlbuild_core::full_compile::main::named_full_compile_reason::named_full_compile_reason;
use sqlbuild_core::full_compile::models::FullCompileReason;
use sqlbuild_python_base::compile_context::main::delta::reset::reset;
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// Run one compile command request, replaying the previous compile when nothing changed.
#[pyfunction]
pub fn run_compile<'py>(request: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let py: Python<'py> = request.py();
    let attempt: Bound<'py, PyAny> = attempt_compile_reuse(&reuse_request(request)?)?;
    let exit_code: Bound<'py, PyAny> = native_field(&attempt, "exit_code")?;
    let hit: bool = native_field(&attempt, "outcome")?.eq(outcome(py, HIT)?)?;
    if hit && !exit_code.is_none() {
        return Ok(exit_code);
    }
    let missed: bool = native_field(&attempt, "outcome")?.eq(outcome(py, MISS)?)?;
    let code: PyResult<i64> = if missed && delta_enabled() {
        compiled_with_delta(request, &attempt)
    } else {
        let reason: FullCompileReason = if missed {
            DELTA_OFF
        } else if hit {
            OUTPUT_UNREADABLE
        } else {
            native_field(&attempt, "bypass_reason")?
                .extract::<Option<String>>()?
                .and_then(|name| named_full_compile_reason(&name))
                .unwrap_or(REUSE_OFF)
        };
        announce(py, reason.into(), edited_files(&attempt)?)
            .and_then(|()| run_compile_command(py, request.clone(), Some(attempt)))
    };
    finished(py, code)
}

/// End the command: say why a full compile that raised ran in full, then forget this compile's delta and notice state.
fn finished(py: Python<'_>, code: PyResult<i64>) -> PyResult<Bound<'_, PyAny>> {
    let printed: PyResult<()> = if code.is_err() {
        settle(py, false)
    } else {
        Ok(())
    };
    clear();
    reset();
    disarm();
    printed?;
    code.and_then(|value| pyo3::IntoPyObjectExt::into_bound_py_any(value, py))
}
