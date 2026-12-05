//! The tags each model inherits from `[defaults]` or a `[path_defaults]` entry rather than declaring in its header.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::{PyDict, PyDictMethods};
use sqlbuild_model_config::path_defaults::main::select_path_default::select_path_default;
use sqlbuild_model_config::path_defaults::models::PathDefaultChoice;
use sqlbuild_python_base::records::main::fields::field::field;

use crate::project_snapshot::constants::TAGS_KEY;

/// The `tags` list of a config mapping, or none when it has none.
fn tags_of(values: Option<Bound<'_, PyAny>>) -> PyResult<BTreeSet<String>> {
    match values {
        Some(tags) if !tags.is_none() => Ok(tags.extract::<Vec<String>>()?.into_iter().collect()),
        _ => Ok(BTreeSet::new()),
    }
}

/// `(model:<name>, tag)` to the table that gave the model that tag, such as `[path_defaults."marts"]`, for every tag its header doesn't declare.
pub(crate) fn inherited_tags(
    project: &Bound<'_, PyAny>,
    discovered_inputs: &Bound<'_, PyAny>,
) -> PyResult<BTreeMap<(String, String), String>> {
    let config: Bound<'_, PyAny> = field(discovered_inputs, "project_config")?;
    let defaults: BTreeSet<String> = tags_of(Some(field(&field(&config, "defaults")?, TAGS_KEY)?))?;
    let path_defaults: Bound<'_, PyDict> = field(&config, "path_defaults")?.cast_into()?;
    let path_keys: Vec<String> = path_defaults.keys().extract()?;
    let mut headers: HashMap<String, BTreeSet<String>> = HashMap::new();
    for model_file in field(discovered_inputs, "model_files")?.try_iter()? {
        let model_file: Bound<'_, PyAny> = model_file?;
        let header: Bound<'_, PyDict> = field(&model_file, "header_values")?.cast_into()?;
        headers.insert(
            field(&model_file, "relative_path")?.str()?.extract()?,
            tags_of(header.get_item(TAGS_KEY)?)?,
        );
    }
    let mut inherited: BTreeMap<(String, String), String> = BTreeMap::new();
    for model in field(project, "models")?.try_iter()? {
        let model: Bound<'_, PyAny> = model?;
        let name: String = field(&model, "name")?.extract()?;
        let relative_path: String = field(&model, "relative_path")?.str()?.extract()?;
        let own: BTreeSet<String> = headers.remove(&relative_path).unwrap_or_default();
        let mut tables: Vec<(String, BTreeSet<String>)> =
            vec![("[defaults]".to_owned(), defaults.clone())];
        if let PathDefaultChoice::Selected(Some(key)) =
            select_path_default(&relative_path, &path_keys)
        {
            let values: Bound<'_, PyDict> = path_defaults.as_any().get_item(&key)?.cast_into()?;
            tables.push((
                format!("[path_defaults.\"{key}\"]"),
                tags_of(values.get_item(TAGS_KEY)?)?,
            ));
        }
        for (table, tags) in tables {
            for tag in tags.difference(&own) {
                inherited.insert((format!("model:{name}"), tag.clone()), table.clone());
            }
        }
    }
    Ok(inherited)
}
