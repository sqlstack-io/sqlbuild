//! The model sinks each configured target sets in `[targets.<target>.sinks]`, the local file's over the project file's.

use std::collections::BTreeMap;

use pyo3::prelude::{PyAnyMethods, PyResult};
use pyo3::types::{PyDict, PyDictMethods};
use sqlbuild_config::command_connection::constants::LOCAL_CONFIG_FILENAME;
use sqlbuild_core::constants::PROJECT_CONFIG_FILENAME;
use sqlbuild_python_base::records::main::fields::field::field as native_field;

use crate::compile_driver::_helpers::model_sinks::{MODEL_SINKS_KEY, SINK_ENABLED_KEY};
use crate::compile_driver::_helpers::source_connections::toml_value;
use crate::compile_driver::models::{ProjectConfiguration, TargetSink, TargetSinks};

/// Every target either file configures, with its sinks: `enabled` overlays as Recall's does, and the local file's keys overlay the project file's.
pub fn configured_target_sinks(
    config: &ProjectConfiguration<'_, '_>,
) -> PyResult<BTreeMap<String, TargetSinks>> {
    let mut targets: BTreeMap<String, TargetSinks> = BTreeMap::new();
    for (document, file) in [
        (config.project_config, PROJECT_CONFIG_FILENAME),
        (config.local_config, LOCAL_CONFIG_FILENAME),
    ] {
        for (name, target) in native_field(document, "targets")?.cast::<PyDict>()?.iter() {
            let merged: &mut TargetSinks = targets.entry(name.extract()?).or_insert(TargetSinks {
                file,
                sinks: BTreeMap::new(),
            });
            for (sink, entry) in native_field(&target, MODEL_SINKS_KEY)?
                .cast::<PyDict>()?
                .iter()
            {
                let Some(toml::Value::Table(mut settings)) = toml_value(&entry)? else {
                    continue;
                };
                let enabled: Option<bool> = settings
                    .remove(SINK_ENABLED_KEY)
                    .and_then(|value| value.as_bool());
                let existing: &mut TargetSink =
                    merged.sinks.entry(sink.extract()?).or_insert(TargetSink {
                        settings: toml::Table::new(),
                        enabled: true,
                        decided: file,
                        file,
                    });
                if !settings.is_empty() {
                    existing.file = file;
                }
                existing.settings.extend(settings);
                if let Some(enabled) = enabled {
                    existing.enabled = enabled;
                    existing.decided = file;
                }
            }
        }
    }
    Ok(targets)
}
