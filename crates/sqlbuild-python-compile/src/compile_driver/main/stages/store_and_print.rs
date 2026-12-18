//! Store a finished compile for reuse, then print its recorded output.

use crate::compile_command::main::invocation::write_reusable_compile::write_reusable_compile;
use crate::compile_driver::types::PhasesOutcome;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// Store a finished compile for reuse, then print its recorded output.
pub fn store_and_print<'py>(
    (request, attempt): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    output: &Bound<'py, PyAny>,
    phases: PhasesOutcome<'py>,
) -> PyResult<i64> {
    let (outcome, input_reads, artifact_writes): PhasesOutcome<'py> = phases;
    let stored: PyResult<()> = write_reusable_compile(
        (attempt, output),
        &outcome,
        (input_reads, artifact_writes),
        native_field(request, "json_output")?,
    );
    let printed: PyResult<Bound<'py, PyAny>> = output.call_method0("print_stdout");
    printed?;
    stored?;
    Ok(outcome.exit_code)
}
