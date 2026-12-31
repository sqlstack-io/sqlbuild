use crate::compile_command::_helpers::artifacts::prepared_artifacts::PreparedCompileArtifacts;
use pyo3::prelude::{Bound, PyAny, PyResult};

/// Stage immutable native inputs for fresh output while the graph is built.
pub(crate) fn stage_inputs(
    manager: &Bound<'_, PyAny>,
    directory: &Bound<'_, PyAny>,
    inputs: &Bound<'_, PyAny>,
) -> PyResult<()> {
    if let Ok(prepared) = manager.cast_exact::<PreparedCompileArtifacts>() {
        PreparedCompileArtifacts::stage_inputs(prepared, directory, inputs)?;
    }
    Ok(())
}
