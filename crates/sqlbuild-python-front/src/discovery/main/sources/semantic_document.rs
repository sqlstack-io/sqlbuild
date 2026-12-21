//! The `target/semantic.json` text of a discovered project, when it declares semantics.

use std::collections::HashMap;

use crate::discovery::_helpers::sources::semantic_files::semantic_text;
use crate::discovery::models::NativeModelFile;
use pyo3::prelude::{Bound, Py, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// The `target/semantic.json` text of `discovered`, unless it is `None`, each model's relation read from `relations`; `None` when the project declares no semantics.
pub fn semantic_document(
    discovered: &Bound<'_, PyAny>,
    relations: &HashMap<String, String>,
) -> PyResult<Option<String>> {
    if discovered.is_none() {
        return Ok(None);
    }
    let project_dir: Bound<'_, PyAny> = native_field(discovered, "project_dir")?;
    if project_dir.is_none() {
        return Ok(None);
    }
    let extra_paths: Vec<String> =
        native_field(&native_field(discovered, "project_config")?, "extra_paths")?.extract()?;
    let model_files: Vec<Py<NativeModelFile>> =
        native_field(discovered, "model_files")?.extract()?;
    semantic_text(&project_dir, &extra_paths, &model_files, relations)
}
