//! In a delta, the lint files with every file the lint selected read in, as a full lint walk reads it.

use crate::rules::models::LintFile;
use pyo3::PyResult;
use sqlbuild_python_base::compile_context::main::delta::injection::injection;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// In a delta, `files` with each `selected` path it lacks read in. A delta reads only the changed files, but the lint also selects every file the rule cache holds no findings for, such as a macro body the cache cannot key or a file whose entry is gone; linting such a file without its text would find nothing and cache that.
pub fn selected_files(
    mut files: Vec<LintFile>,
    selected: &BTreeSet<PathBuf>,
) -> PyResult<Vec<LintFile>> {
    if injection().is_none() {
        return Ok(files);
    }
    let read: BTreeSet<PathBuf> = files.iter().map(|file| file.path.clone()).collect();
    for path in selected.difference(&read) {
        let contents: String = std::fs::read_to_string(path)
            .map_err(|error| pyo3::exceptions::PyOSError::new_err(error.to_string()))?;
        files.push(LintFile {
            path: path.clone(),
            contents,
        });
    }
    Ok(files)
}
