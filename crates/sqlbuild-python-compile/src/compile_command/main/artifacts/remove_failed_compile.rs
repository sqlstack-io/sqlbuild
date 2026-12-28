//! Delete `target/compiled-failed/`, which only the latest compile whose analysis found errors owns.

use pyo3::prelude::PyResult;
use sqlbuild_cache::project_reuse::constants::FAILED_COMPILED_DIRECTORY_NAME;
use sqlbuild_core::missing_files::main::unless_missing::unless_missing;
use std::path::Path;

/// Delete `target/compiled-failed/`, which only the latest compile whose analysis found errors owns.
pub fn remove_failed_compile(target: &Path) -> PyResult<()> {
    Ok(unless_missing(std::fs::remove_dir_all(
        target.join(FAILED_COMPILED_DIRECTORY_NAME),
    ))?)
}
