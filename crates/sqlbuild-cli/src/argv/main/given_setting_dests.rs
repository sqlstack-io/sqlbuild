//! The settings a command line gives itself, which the settings of a job it names never override.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value as Json;
use sqlbuild_analysis::job_settings::constants::VARS_SETTING;
use sqlbuild_analysis::job_settings::main::given_setting_names::given_setting_names;

use crate::argv::_helpers::job_settings::IntegerHost;
use crate::argv::_helpers::values::merge_vars;
use crate::argv::main::parse_cli_arguments::parse_cli_arguments;
use crate::argv::models::{ArgvSettings, Namespace, Value};

/// The destination of every option `argv` writes, however abbreviated, and each variable of `--vars` on its own; `None` if it fails to parse.
#[must_use]
pub fn given_setting_dests(argv: &[String]) -> Option<BTreeSet<String>> {
    let mut host: IntegerHost = IntegerHost;
    let settings: ArgvSettings = ArgvSettings {
        columns: 80,
        use_color: false,
    };
    let outcome = parse_cli_arguments(argv, Vec::new(), settings, &mut host);
    let namespace: Namespace = match outcome.parsed {
        Ok(namespace) => namespace,
        Err(_exit_status) => return None,
    };
    let given: BTreeMap<String, Json> = outcome
        .given
        .into_iter()
        .map(|dest| {
            let value: Json = match namespace.get(&dest) {
                Some(Value::Str(vars)) if dest == VARS_SETTING => {
                    merge_vars(&[vars]).map_or(Json::Null, Json::Object)
                }
                _ => Json::Null,
            };
            (dest, value)
        })
        .collect();
    Some(given_setting_names(&given))
}
