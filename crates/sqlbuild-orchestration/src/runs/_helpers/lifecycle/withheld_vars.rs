//! A variable shows its name to every reader and its value only to one who holds view.sql on every current node of the target; stored runs keep the values.

use std::collections::BTreeMap;

use serde_json::{Map, Value};
use uuid::Uuid;

use crate::credentials::models::Action;
use crate::declarations::constants::WITHHELD_SETTING;
use crate::runs::constants::VARS_SETTING;
use crate::runs::models::{RunRecord, ShownVariable};
use crate::snapshots::main::write_sets::holds_on_current_nodes::holds_on_current_nodes;
use crate::store::errors::ControlError;
use crate::store::models::ControlTransaction;

const VARS_OPTION: &str = "--vars";
const OPTIONS_TERMINATOR: &str = "--";
/// `--v`, the shortest abbreviation the command parser can read as `--vars` (where no other option starts with it).
const SHORTEST_VARS_ABBREVIATION: usize = 3;

/// Whether the person may read variable values on the target: view.sql on every node of its current snapshot, decided without recording a denial.
pub(crate) async fn reads_variable_values(
    transaction: ControlTransaction,
    principal_id: Uuid,
    (location_id, target): (Uuid, &str),
) -> Result<(ControlTransaction, bool), ControlError> {
    holds_on_current_nodes(
        transaction,
        principal_id,
        (Action::ViewSql, location_id, target),
    )
    .await
}

/// `settings`' variables by name, each with its value when `values` is set, taken out of `settings`; a job may declare them as JSON text.
pub(crate) fn shown_variables(
    settings: &mut BTreeMap<String, Value>,
    values: bool,
) -> Vec<ShownVariable> {
    let vars: Map<String, Value> = match settings.remove(VARS_SETTING) {
        Some(Value::Object(vars)) => vars,
        Some(Value::String(text)) => match serde_json::from_str::<Value>(&text) {
            Ok(Value::Object(vars)) => vars,
            _ => return Vec::new(),
        },
        _ => return Vec::new(),
    };
    let mut shown: Vec<ShownVariable> = vars
        .into_iter()
        .map(|(name, value)| ShownVariable {
            name,
            value: values.then_some(value),
        })
        .collect();
    shown.sort_by(|left, right| left.name.cmp(&right.name));
    shown
}

/// `run` as a reader sees it: its variables by name, with their values in them and in its command only when `values` is set.
pub(crate) fn shown_run(mut run: RunRecord, values: bool) -> RunRecord {
    (run.command, run.variables) = shown_command(run.command, &mut run.settings, values);
    run
}

/// A run's command and the variables taken out of its `settings`, as a reader sees them: values only when `values` is set.
pub(crate) fn shown_command(
    command: Option<Vec<String>>,
    settings: &mut BTreeMap<String, Value>,
    values: bool,
) -> (Option<Vec<String>>, Vec<ShownVariable>) {
    let variables = shown_variables(settings, values);
    match values {
        true => (command, variables),
        false => (command.map(withheld_command), variables),
    }
}

/// `command` with each `--vars` value withheld in the form it was typed: `{"name":"[REDACTED]"}` or `name=[REDACTED]`, after `--vars` or `--vars=`.
fn withheld_command(command: Vec<String>) -> Vec<String> {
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
