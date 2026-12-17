//! In a delta, refuses when the rule cache holds no findings for a model the delta did not recompile.

use pyo3::PyResult;
use sqlbuild_python_base::compile_context::main::delta::delta_unsupported::delta_unsupported;
use sqlbuild_python_base::compile_context::main::delta::injection::injection;
use std::collections::BTreeSet;

/// In a delta, refuses when a `missed` model path is not among the `recompiled` ones. A delta holds compiled SQL, dynamic columns and fix targets only for the models it recompiles, so linting an unchanged model there would differ from a full compile, and the cache would keep that result under the model's identity.
pub fn missed_models<'a>(
    missed: &[(String, String)],
    recompiled: impl Iterator<Item = &'a str>,
) -> PyResult<()> {
    if injection().is_none() {
        return Ok(());
    }
    let recompiled: BTreeSet<&str> = recompiled.collect();
    if missed
        .iter()
        .any(|(path, _)| !recompiled.contains(path.as_str()))
    {
        return Err(delta_unsupported(
            "the Rules cache holds no findings for an unchanged model",
        ));
    }
    Ok(())
}
