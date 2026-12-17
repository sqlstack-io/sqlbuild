//! The settings a command gives itself, which those of a job it names never override.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value as Json;

use crate::job_settings::constants::{GIVEN_VARIABLE_PREFIX, VARS_SETTING};

/// How the given settings name `variable` of `vars`.
fn given_variable(variable: &String) -> String {
    format!("{GIVEN_VARIABLE_PREFIX}{variable}")
}

/// Setting `name` as given, or each of its variables when it is `vars`.
fn given_names((name, value): (&String, &Json)) -> Vec<String> {
    match (name.as_str(), value) {
        (VARS_SETTING, Json::Object(vars)) => vars.keys().map(given_variable).collect(),
        _ => vec![name.clone()],
    }
}

/// Each setting `settings` gives, but each of its variables on its own, so a named job's other variables still apply.
#[must_use]
pub fn given_setting_names(settings: &BTreeMap<String, Json>) -> BTreeSet<String> {
    settings.iter().flat_map(given_names).collect()
}
