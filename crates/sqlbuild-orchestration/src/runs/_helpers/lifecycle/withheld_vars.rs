//! Runs as a reader sees them: `--vars` values withheld, in settings and command, from one who may not read them; stored runs keep the values.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};
use uuid::Uuid;

use crate::declarations::constants::WITHHELD_SETTING;
use crate::declarations::models::ShownVariable;
use crate::runs::main::listings::reads_variable_values::reads_variable_values;
use crate::runs::main::listings::shown_variables::shown_variables;
use crate::runs::models::RunRecord;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

const VARS_OPTION: &str = "--vars";
const OPTIONS_TERMINATOR: &str = "--";
/// `--v`, the shortest abbreviation the command parser can read as `--vars` (where no other option starts with it).
const SHORTEST_VARS_ABBREVIATION: usize = 3;

/// `runs` as the person sees them on the target: their variables' values only with view.sql on every one of `nodes`, its current nodes.
pub(crate) async fn shown_runs(
    transaction: ControlTransaction,
    principal_id: Uuid,
    (location_id, target, nodes): (Uuid, &str, BTreeSet<String>),
    runs: Vec<RunRecord>,
) -> Result<(ControlTransaction, Vec<RunRecord>), ControlError> {
    let (transaction, values) =
        reads_variable_values(transaction, principal_id, (location_id, target, nodes)).await?;
    let shown: Vec<RunRecord> = runs.into_iter().map(|run| shown_run(run, values)).collect();
    Ok((transaction, shown))
}

/// `settings` without their variables, and the variables as the person sees them on the target, whose current nodes are `nodes`.
pub(crate) async fn shown_settings_variables(
    transaction: ControlTransaction,
    principal_id: Uuid,
    (location_id, target, nodes): (Uuid, &str, BTreeSet<String>),
    settings: BTreeMap<String, Value>,
) -> Result<
    (
        ControlTransaction,
        (BTreeMap<String, Value>, Vec<ShownVariable>),
    ),
    ControlError,
> {
    let (transaction, values) =
        reads_variable_values(transaction, principal_id, (location_id, target, nodes)).await?;
    Ok((transaction, shown_variables(settings, values)))
}

/// `run` as a reader sees it: its variables by name, with their values in them and in its command only when `values` is set.
pub(crate) fn shown_run(run: RunRecord, values: bool) -> RunRecord {
    let (command, settings, variables) = shown_command(run.command, run.settings, values);
    RunRecord {
        command,
        settings,
        variables,
        ..run
    }
}

/// A run's command, its `settings` without their variables, and those variables, as a reader sees them: values only when `values` is set.
pub(crate) fn shown_command(
    command: Option<Vec<String>>,
    settings: BTreeMap<String, Value>,
    values: bool,
) -> (
    Option<Vec<String>>,
    BTreeMap<String, Value>,
    Vec<ShownVariable>,
) {
    let (settings, variables) = shown_variables(settings, values);
    match values {
        true => (command, settings, variables),
        false => (command.map(withheld_command), settings, variables),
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
