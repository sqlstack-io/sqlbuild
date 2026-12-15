//! Run reads name the variables a run set but withhold their values, as the job page does; stored runs keep them.

use std::collections::BTreeMap;

use serde::Serializer;
use serde_json::{Map, Value};

use crate::declarations::constants::WITHHELD_SETTING;
use crate::runs::constants::VARS_SETTING;

const VARS_OPTION: &str = "--vars";
const OPTIONS_TERMINATOR: &str = "--";
/// `--v`, the shortest abbreviation the command parser can read as `--vars` (where no other option starts with it).
const SHORTEST_VARS_ABBREVIATION: usize = 3;

/// `settings` with each variable's value shown as `[REDACTED]` under its own name.
pub(crate) fn withheld_settings(mut settings: BTreeMap<String, Value>) -> BTreeMap<String, Value> {
    if let Some(vars) = settings.get_mut(VARS_SETTING) {
        *vars = match vars {
            Value::Object(values) => withheld_names(values),
            _ => Value::String(WITHHELD_SETTING.into()),
        };
    }
    settings
}

/// Serializes `settings` as [`withheld_settings`] shows them, for a response that must not carry variable values.
pub(crate) fn serialize_withheld_settings<S: Serializer>(
    settings: &BTreeMap<String, Value>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serde::Serialize::serialize(&withheld_settings(settings.clone()), serializer)
}

/// `command` with each `--vars` value withheld in the form it was typed: `{"name":"[REDACTED]"}` or `name=[REDACTED]`, after `--vars` or `--vars=`.
pub(crate) fn withheld_command(command: Vec<String>) -> Vec<String> {
    let mut shown: Vec<String> = Vec::with_capacity(command.len());
    let mut tokens = command.into_iter().peekable();
    while let Some(token) = tokens.next() {
        match token.split_once('=') {
            _ if token == OPTIONS_TERMINATOR => {
                shown.push(token);
                shown.extend(tokens);
                break;
            }
            Some((option, value)) if vars_option(option) => {
                shown.push(format!("{option}={}", withheld_value(value)));
            }
            None if vars_option(&token) => {
                shown.push(token);
                if let Some(value) = tokens.next_if(|value| !value.starts_with('-')) {
                    shown.push(withheld_value(&value));
                }
            }
            _ => shown.push(token),
        }
    }
    shown
}

/// Whether the command parser can read `option` as `--vars`.
fn vars_option(option: &str) -> bool {
    option.len() >= SHORTEST_VARS_ABBREVIATION && VARS_OPTION.starts_with(option)
}

/// One `--vars` value with its values withheld: a JSON object keeps its keys, `KEY=VALUE` its key, anything else shows nothing.
fn withheld_value(value: &str) -> String {
    if let Ok(Value::Object(values)) = serde_json::from_str::<Value>(value) {
        return withheld_names(&values).to_string();
    }
    match value.split_once('=') {
        Some((name, _)) if !value.trim_start().starts_with('{') => {
            format!("{name}={WITHHELD_SETTING}")
        }
        _ => WITHHELD_SETTING.to_owned(),
    }
}

/// `values`' names, each with `[REDACTED]` as its value.
fn withheld_names(values: &Map<String, Value>) -> Value {
    Value::Object(
        values
            .keys()
            .map(|name| (name.clone(), Value::String(WITHHELD_SETTING.into())))
            .collect(),
    )
}
