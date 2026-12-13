//! The block a command that starts from a past run's settings prints before it runs.

use std::collections::BTreeMap;

use serde_json::Value as Json;

use crate::argv::main::command_settings_arguments::command_settings_arguments;
use crate::argv::main::verb_position::verb_position;
use crate::run_selectors::models::InheritedCommand;

/// The flag that leads each of a run's vars, which the vars after the first line up under.
const VARS_FLAG: &str = "--vars ";

/// Each setting `inherited` runs with as the flag that gives it, and where it came from: the past run, or the command line with the value it replaced; each of the run's settings a flag it gives replaced is listed too. Empty when it traces none.
pub fn setting_source_lines(inherited: &InheritedCommand) -> Result<Vec<String>, String> {
    let Some(verb) = verb_position(&inherited.argv).map(|at| &inherited.argv[at]) else {
        return Ok(Vec::new());
    };
    if inherited.sources.is_empty() {
        return Ok(Vec::new());
    }
    let mut rows: Vec<(String, String)> = Vec::new();
    let mut in_vars: bool = false;
    for source in &inherited.sources {
        let run: &str = &source.run;
        let shown: &Json = match (&source.value, &source.run_value) {
            (Some(value), _) | (None, Some(value)) => value,
            (None, None) => continue,
        };
        let flag: String = match &source.var {
            Some(var) => {
                let lead: String = if in_vars {
                    " ".repeat(VARS_FLAG.len())
                } else {
                    VARS_FLAG.to_owned()
                };
                format!("{lead}{var}={}", text(shown))
            }
            None => {
                let setting = BTreeMap::from([(source.setting.clone(), shown.clone())]);
                let flags: Vec<String> = command_settings_arguments(verb, &setting)?;
                if flags.is_empty() {
                    format!("{}={}", source.setting, text(shown))
                } else {
                    flags.join(" ")
                }
            }
        };
        in_vars = source.var.is_some();
        let origin: String = match (&source.value, &source.run_value) {
            (Some(value), Some(had)) if value == had => format!("from run {run}"),
            (Some(_), Some(had)) => format!("from command line (run {run} had {})", text(had)),
            (Some(_), None) => "from command line".to_owned(),
            (None, _) => format!("from run {run}, replaced by the command line"),
        };
        rows.push((flag, origin));
    }
    let width: usize = rows
        .iter()
        .map(|(flag, _)| flag.chars().count())
        .max()
        .unwrap_or(0);
    let mut lines: Vec<String> = vec![format!("Settings for this {verb}")];
    lines.extend(
        rows.into_iter()
            .map(|(flag, origin)| format!("  {flag:<width$}  {origin}")),
    );
    Ok(lines)
}

/// A setting's value as a person types it: a string as it is, anything else as JSON.
fn text(value: &Json) -> String {
    match value {
        Json::String(text) => text.clone(),
        other => other.to_string(),
    }
}
