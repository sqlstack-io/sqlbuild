//! The files one Python node module's imports and package initializers run, for its identity.

use std::path::PathBuf;

use pyo3::prelude::Python;
use pyo3::pyfunction;
use sqlbuild_pysource::module_imports::main::imported_files::imported_files;

/// The package initializers enclosing `path`, then the files `source`'s imports run from
/// `search_roots`, in first-seen order without repeats.
#[pyfunction]
#[pyo3(signature = (*, path, source, search_roots))]
pub fn python_imported_files(
    py: Python<'_>,
    path: PathBuf,
    source: &str,
    search_roots: Vec<PathBuf>,
) -> Vec<PathBuf> {
    let version = py.version_info();
    imported_files(&path, source, &search_roots, (version.major, version.minor))
}
