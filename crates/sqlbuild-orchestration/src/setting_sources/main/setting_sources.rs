//! Where each of a command's settings came from, when it starts from a past run's.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::setting_sources::constants::VARS_SETTING;
use crate::setting_sources::models::SettingSource;

/// Each setting of `settings`, the command's own merged over what `run` recorded, and each setting of the run's that a flag of the command's replaced, by name; `vars` gives one row per var.
#[must_use]
pub fn setting_sources(
    (run, recorded): (&str, &BTreeMap<String, Value>),
    settings: &BTreeMap<String, Value>,
) -> Vec<SettingSource> {
    let names: BTreeSet<&String> = recorded.keys().chain(settings.keys()).collect();
    let mut sources: Vec<SettingSource> = Vec::new();
    for name in names {
        let (value, run_value) = (settings.get(name), recorded.get(name));
        let row = |var: Option<&String>, value: Option<&Value>, run_value: Option<&Value>| {
            SettingSource {
                setting: name.clone(),
                var: var.cloned(),
                value: value.cloned(),
                run: run.to_owned(),
                run_value: run_value.cloned(),
            }
        };
        match (name.as_str(), value, run_value) {
            (VARS_SETTING, Some(Value::Object(vars)), run_vars)
                if run_vars.is_none_or(Value::is_object) =>
            {
                let run_vars = run_vars.and_then(Value::as_object);
                let keys: BTreeSet<&String> = vars
                    .keys()
                    .chain(run_vars.into_iter().flat_map(|run_vars| run_vars.keys()))
                    .collect();
                sources.extend(keys.into_iter().map(|key| {
                    row(
                        Some(key),
                        vars.get(key),
                        run_vars.and_then(|run_vars| run_vars.get(key)),
                    )
                }));
            }
            _ => sources.push(row(None, value, run_value)),
        }
    }
    sources
}
