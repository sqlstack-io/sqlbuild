//! Which selected models a drifted source reaches.

use crate::planner_resolution::models::SourceReader;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_project::compiled_views::main::compiled_models::model_key::model_key;
use sqlbuild_python_project::compiled_views::main::compiled_models::name_object::name_object;
use sqlbuild_python_project::compiled_views::main::compiled_models::references::references;
use sqlbuild_python_project::compiled_views::main::project::compiled_models::compiled_models;
use std::collections::{BTreeSet, HashSet};

/// Each selected model with the sources and models it references.
pub(crate) fn selected_readers(
    project: &Bound<'_, PyAny>,
    selected_keys: &Bound<'_, PyAny>,
) -> PyResult<Vec<SourceReader>> {
    let mut readers: Vec<SourceReader> = Vec::new();
    for model in compiled_models(project)?.try_iter()? {
        let model = model?;
        if !selected_keys.contains(model_key(&model)?)? {
            continue;
        }
        let mut reader = SourceReader {
            model: name_object(&model)?.extract()?,
            sources: BTreeSet::new(),
            models: BTreeSet::new(),
        };
        for reference in references(&model)?.try_iter()? {
            let reference = reference?;
            let kind = native_field(&reference, "ref_kind")?;
            let name: String = native_field(&reference, "ref_name")?.extract()?;
            if kind.eq("source")? {
                reader.sources.insert(name);
            } else if kind.eq("ref")? {
                reader.models.insert(name);
            }
        }
        readers.push(reader);
    }
    Ok(readers)
}

/// The readers that reference a drifted source directly or through other readers.
pub(crate) fn affected_models(
    readers: &[SourceReader],
    drifted: &HashSet<String>,
) -> HashSet<String> {
    let mut affected: HashSet<String> = HashSet::new();
    let mut grew = !drifted.is_empty();
    while grew {
        grew = false;
        for reader in readers {
            if !affected.contains(&reader.model)
                && (reader.sources.iter().any(|name| drifted.contains(name))
                    || reader.models.iter().any(|name| affected.contains(name)))
            {
                affected.insert(reader.model.clone());
                grew = true;
            }
        }
    }
    affected
}
