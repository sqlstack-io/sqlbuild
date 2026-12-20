//! Check each model's sinks with SQLLoad on every target that delivers them, naming the model, the sink, the target and the file.

use std::collections::BTreeMap;

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_load::model_sinks::models::ModelSinkDeclaration;
use sqlbuild_load::warehouses::main::load_warehouse::load_warehouse;
use sqlbuild_python_base::records::main::construct::new_error::new_error;
use sqlbuild_python_base::records::types::ErrorId;
use sqlload::column_types::models::Warehouse;

use crate::compile_driver::_helpers::model_sinks::{
    SINK_FULL_REFRESH_KEY, SINK_TABLE_KEY, SINK_TARGETS_KEY, SINK_TO_KEY, check_on_target,
    header_sinks, listed_targets,
};
use crate::compile_driver::main::configured_target_sinks::configured_target_sinks;
use crate::compile_driver::models::{ConnectionRoles, ProjectConfiguration, TargetSinks};
use crate::contracts::main::resolve_effective_adapter_name::resolve_effective_adapter_name;
use crate::discovery::models::{ModelFileTexts, NativeModelFile};

/// Reject the first model sink whose connection is one of SQLBuild's or unknown, or whose keys SQLLoad refuses, on a target it delivers on.
pub fn reject_invalid_sinks(
    config: &ProjectConfiguration<'_, '_>,
    model_files: &Bound<'_, PyAny>,
) -> PyResult<()> {
    let mut targets: Option<BTreeMap<String, TargetSinks>> = None;
    let mut warehouse: Option<(Warehouse, bool)> = None;
    let mut roles: BTreeMap<String, ConnectionRoles> = BTreeMap::new();
    for model in model_files.try_iter()? {
        let model: Bound<'_, PyAny> = model?;
        let entries: Vec<toml::Table> = header_sinks(&model)?;
        if entries.is_empty() {
            continue;
        }
        let ModelFileTexts {
            name,
            relative_path: path,
            ..
        } = model
            .cast::<NativeModelFile>()?
            .get()
            .path_texts(model.py())?;
        let targets: &BTreeMap<String, TargetSinks> = match &mut targets {
            Some(targets) => targets,
            empty => empty.insert(configured_target_sinks((
                config.project_config,
                config.local_config,
            ))?),
        };
        let warehouse: (Warehouse, bool) = match warehouse {
            Some(found) => found,
            None => *warehouse.insert(model_warehouse(config, (&name, &path))?),
        };
        for mut settings in entries {
            let Some(toml::Value::String(sink)) = settings.remove(SINK_TO_KEY) else {
                continue;
            };
            let listed: Option<Vec<String>> = listed_targets(settings.remove(SINK_TARGETS_KEY));
            settings.remove(SINK_FULL_REFRESH_KEY);
            let table: String = match settings.remove(SINK_TABLE_KEY) {
                Some(toml::Value::String(table)) => table,
                _ => name.clone(),
            };
            let declaration = ModelSinkDeclaration {
                model: name.clone(),
                sink,
                target: String::new(),
                target_keys: toml::Table::new(),
                table,
                settings,
                warehouse,
            };
            check_on_target(
                config,
                (&declaration, &path, listed.as_deref()),
                (targets, &mut roles),
            )?;
        }
    }
    Ok(())
}

/// The warehouse the project's models are in, which their sinks read them through, or the error naming `model`, the first with a sink, at `path`, when SQLLoad can't read that warehouse.
fn model_warehouse(
    config: &ProjectConfiguration<'_, '_>,
    (model, path): (&str, &str),
) -> PyResult<(Warehouse, bool)> {
    let adapter: String =
        resolve_effective_adapter_name(config.project_config, config.local_config)?
            .str()?
            .to_string();
    load_warehouse(&adapter).map_err(|_| {
        new_error(
            config.project_dir.py(),
            ErrorId::CompileInput,
            &format!(
                "{path}: model {model} has sinks, but SQLLoad can't read a {adapter} \
                 warehouse's tables yet, so a {adapter} project can't use sinks"
            ),
            (None, None),
        )
    })
}
