//! The model sinks each configured target sets in `[targets.<target>.sinks]`, the local file's over the project file's.

use std::collections::BTreeMap;

use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::{PyDict, PyDictMethods};
use sqlbuild_config::command_connection::constants::LOCAL_CONFIG_FILENAME;
use sqlbuild_core::constants::PROJECT_CONFIG_FILENAME;
use sqlbuild_python_base::records::main::fields::field::field as native_field;

use crate::compile_driver::_helpers::model_sinks::{MODEL_SINKS_KEY, overlay_sink};
use crate::compile_driver::_helpers::source_connections::toml_value;
use crate::compile_driver::models::{TargetSink, TargetSinks};

/// Every target either file configures, with its sinks: the local file's keys overlay the project file's, and its `enabled`, or its keys alone, decide whether the sink is on.
pub fn configured_target_sinks(
    (project_config, local_config): (&Bound<'_, PyAny>, &Bound<'_, PyAny>),
) -> PyResult<BTreeMap<String, TargetSinks>> {
    let mut targets: BTreeMap<String, TargetSinks> = BTreeMap::new();
    for (document, file) in [
        (project_config, PROJECT_CONFIG_FILENAME),
        (local_config, LOCAL_CONFIG_FILENAME),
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
                let Some(toml::Value::Table(settings)) = toml_value(&entry)? else {
                    continue;
                };
                let sink: String = sink.extract()?;
                let overlaid: TargetSink = overlay_sink(merged.sinks.remove(&sink), settings, file);
                merged.sinks.insert(sink, overlaid);
            }
        }
    }
    Ok(targets)
}
