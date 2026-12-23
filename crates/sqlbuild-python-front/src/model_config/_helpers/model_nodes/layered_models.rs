//! Each model file's config, layered from `[defaults]`, its `[path_defaults]` entry and its header.

use crate::model_config::main::config::config_object::config_object;
use crate::model_config::main::model_nodes::raised_config_error::raised_config_error;
use std::collections::HashMap;

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::{PyDict, PyDictMethods, PyListMethods, PyStringMethods};
use sqlbuild_model_config::config_values::main::kept_repeated_key_settings::kept_repeated_key_settings;
use sqlbuild_model_config::config_values::main::layered_config::layered_config;
use sqlbuild_model_config::path_defaults::main::select_path_default::select_path_default;
use sqlbuild_model_config::path_defaults::models::PathDefaultChoice;

use crate::model_config::_helpers::config::config_nodes::{PyConfigEntries, config_entries};
use crate::model_config::_helpers::model_nodes::project_defaults::project_defaults_mapping;
use crate::model_config::types::PyConfigNode;
use sqlbuild_python_base::records::main::fields::field::field as native_field;

/// Call `visit` with each model file of `inputs` and its layered config entries.
pub(crate) fn each_layered_model<'py>(
    inputs: &Bound<'py, PyAny>,
    visit: &mut dyn FnMut(&Bound<'py, PyAny>, &PyConfigEntries) -> PyResult<()>,
) -> PyResult<()> {
    let py = inputs.py();
    let project_config: Bound<'py, PyAny> = native_field(inputs, "project_config")?;
    let defaults: PyConfigEntries = config_entries(&project_defaults_mapping(&native_field(
        &project_config,
        "defaults",
    )?)?)?;
    let path_defaults: Bound<'py, PyDict> =
        native_field(&project_config, "path_defaults")?.cast_into()?;
    let path_keys: Vec<String> = path_defaults
        .keys()
        .iter()
        .map(|key| key.extract::<String>())
        .collect::<PyResult<_>>()?;
    let text = |item: &PyConfigNode| -> PyResult<String> {
        Ok(config_object(py, item)?
            .str()?
            .to_string_lossy()
            .into_owned())
    };
    let mut layers: HashMap<String, PyConfigEntries> = HashMap::new();
    for model_file in native_field(inputs, "model_files")?.try_iter()? {
        let model_file: Bound<'py, PyAny> = model_file?;
        let relative_path: String = native_field(&model_file, "relative_path")?
            .str()?
            .extract()?;
        let mut values: PyConfigEntries = defaults.clone();
        match select_path_default(&relative_path, &path_keys) {
            PathDefaultChoice::Selected(Some(key)) => {
                if !layers.contains_key(&key) {
                    let layer: Bound<'py, PyDict> =
                        path_defaults.as_any().get_item(&key)?.cast_into()?;
                    layers.insert(key.clone(), config_entries(&layer)?);
                }
                values = layered_config(&values, &layers[&key], &text)?.entries;
            }
            PathDefaultChoice::Selected(None) => {}
            PathDefaultChoice::Conflict(error) => return Err(raised_config_error(py, error)),
        }
        let header: Bound<'py, PyDict> = native_field(&model_file, "header_values")?.cast_into()?;
        let header: PyConfigEntries = config_entries(&header)?;
        values =
            kept_repeated_key_settings(layered_config(&values, &header, &text)?.entries, &header);
        visit(&model_file, &values)?;
    }
    Ok(())
}
