//! Which required destination tables a plan leaves out, and the plan lines SQLBuild shows.

use sqlbuild_load::loads::main::load_message::load_message;
use sqlload::loader::models::{ProjectPlan, TablePlan};
use sqlload::project::models::ProjectConfig;

use crate::runs::constants::{NO_OUTCOME, PLAN_SUMMARY_MARKS, SQLLOAD_COMMAND};
use crate::runs::models::LoadedTable;

/// The destination table of every table `plan` loads or leaves as it is, in plan order.
pub(crate) fn planned_tables(plan: &ProjectPlan) -> Vec<String> {
    plan.tables
        .iter()
        .map(|table| table.spec.destination.table.clone())
        .chain(plan.skipped.iter().map(|skipped| {
            skipped
                .destination
                .rsplit('.')
                .next()
                .unwrap_or_default()
                .to_owned()
        }))
        .collect()
}

/// A failure for each table `plan` loads that `loaded` holds no outcome for: a blocked table with why SQLLoad blocked it, so a load that never ran is never a success.
pub(crate) fn unloaded_tables(
    project: &ProjectConfig,
    plan: &ProjectPlan,
    loaded: &[LoadedTable],
) -> Vec<LoadedTable> {
    plan.tables
        .iter()
        .filter(|table| !has_outcome(loaded, table))
        .map(|table| {
            let reasons: Vec<String> = match &table.schema.blocked {
                Some(blocked) => blocked.reasons.clone(),
                None => vec![NO_OUTCOME.to_owned()],
            };
            LoadedTable {
                table: table.outcome_name(),
                loaded: Err(format!(
                    "{}: {}",
                    table.outcome_name(),
                    load_messages(project, reasons).join("; ")
                )),
                changes: Vec::new(),
                warnings: Vec::new(),
                retryable: false,
            }
        })
        .collect()
}

fn has_outcome(loaded: &[LoadedTable], table: &TablePlan) -> bool {
    let name: String = table.outcome_name();
    loaded.iter().any(|done| done.table == name)
}

/// The names in `required` that `planned` doesn't hold, in `required`'s order.
pub(crate) fn missing_tables(required: &[String], planned: &[String]) -> Vec<String> {
    required
        .iter()
        .filter(|table| !planned.contains(table))
        .cloned()
        .collect()
}

/// `sqlload plan`'s lines as shown under a load: no blank lines, `sqlload` command hints or closing summary.
pub(crate) fn shown_plan_lines(lines: Vec<String>) -> Vec<String> {
    lines
        .into_iter()
        .filter(|line| !line.trim().is_empty() && !is_summary(line))
        .map(|line| without_command(&line).to_owned())
        .collect()
}

fn is_summary(line: &str) -> bool {
    PLAN_SUMMARY_MARKS.iter().any(|mark| line.starts_with(mark))
}

fn without_command(line: &str) -> &str {
    match line.rfind(SQLLOAD_COMMAND) {
        Some(index)
            if line[index + SQLLOAD_COMMAND.len()..]
                .chars()
                .all(|character| character.is_ascii_lowercase()) =>
        {
            line[..index].trim_end()
        }
        _ => line,
    }
}

/// `messages` as SQLBuild shows them, about the project's one load: its settings named as `load:` names them.
pub(crate) fn load_messages(project: &ProjectConfig, messages: Vec<String>) -> Vec<String> {
    let Some(load) = project.sources.keys().next() else {
        return messages;
    };
    messages
        .into_iter()
        .map(|message| load_message(load, &message))
        .collect()
}
