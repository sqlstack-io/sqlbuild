//! Check each model's sinks with SQLLoad on every target that delivers them, naming the model, the sink, the target and the file.

use std::collections::BTreeMap;

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use sqlbuild_python_base::records::main::construct::new_error::new_error;
use sqlbuild_python_base::records::types::ErrorId;
use sqlload::column_types::models::Warehouse;

use crate::compile_driver::_helpers::model_sinks::{
    check_on_target, header_sinks, model_warehouse, sink_declaration,
};
use crate::compile_driver::main::configured_target_sinks::configured_target_sinks;
use crate::compile_driver::models::{ConnectionRoles, ProjectConfiguration, TargetSinks};
use crate::discovery::models::{ModelFileTexts, NativeModelFile};

/// Reject the first model sink whose connection is one of SQLBuild's or unknown, or whose keys SQLLoad refuses, on a target it delivers on, or that delivers to a destination another sink delivers to there.
pub fn reject_invalid_sinks(
    config: &ProjectConfiguration<'_, '_>,
    model_files: &Bound<'_, PyAny>,
) -> PyResult<()> {
    let mut targets: Option<BTreeMap<String, TargetSinks>> = None;
    let mut warehouse: Option<(Warehouse, bool)> = None;
    let mut roles: BTreeMap<String, ConnectionRoles> = BTreeMap::new();
    let mut claimed: BTreeMap<(String, String, Option<String>), (String, String, String)> =
        BTreeMap::new();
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
            empty => empty.insert(configured_target_sinks(config)?),
        };
        let warehouse: (Warehouse, bool) = match warehouse {
            Some(found) => found,
            None => *warehouse.insert(model_warehouse(config, (&name, &path))?),
        };
        for settings in entries {
            let Some((declaration, listed)) = sink_declaration(&name, settings, warehouse) else {
                continue;
            };
            let delivered: Vec<(String, String, Option<String>)> = check_on_target(
                config,
                (&declaration, &path, listed.as_deref()),
                (targets, &mut roles),
            )?;
            for (target, destination, path_key) in delivered {
                let claim: (String, String, String) =
                    (name.clone(), declaration.sink.clone(), path.clone());
                if let Some((model, sink, other)) =
                    claimed.insert((target.clone(), destination.clone(), path_key), claim)
                {
                    return Err(new_error(
                        config.project_dir.py(),
                        ErrorId::CompileInput,
                        &format!(
                            "{path}: model {name} sink '{}' on target {target} delivers to \
                             {destination}, as model {model} sink '{sink}' ({other}) does, and \
                             two sinks never write one destination; give each sink its own table",
                            declaration.sink
                        ),
                        (None, None),
                    ));
                }
            }
        }
    }
    Ok(())
}
