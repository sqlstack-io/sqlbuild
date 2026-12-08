//! The verbose build execution context.

use crate::build_command::_helpers::text::{display_value, sanitize};
use crate::build_command::constants::{CONTEXT_LABEL_WIDTH, NOT_SET};
use crate::build_command::models::RunContextFacts;
use crate::cli_text::_helpers::plan_document::run_tests_text;
use crate::cli_text::models::{CliDocument, CliStyle, NamedWarehouseText, WarehousePlacement};
use crate::number_text::main::format_thousands::format_thousands;

/// `true`, the nodes of the named jobs that rebuild theirs from scratch, or `false`.
fn full_refresh(facts: &RunContextFacts) -> String {
    match facts.full_refresh_jobs.as_slice() {
        _ if facts.full_refresh => true.to_string(),
        [] => false.to_string(),
        [job] => format!("nodes of job {}", sanitize(job)),
        jobs => format!("nodes of jobs {}", sanitize(&jobs.join(", "))),
    }
}

/// `off (target prod)`, each source with its value, or `on (default)`.
fn run_tests(facts: &RunContextFacts) -> String {
    if facts.run_tests_sources.is_empty() {
        return "on (default)".to_owned();
    }
    sanitize(&run_tests_text(&facts.run_tests_sources))
}

fn date_vars(facts: &RunContextFacts) -> String {
    match &facts.date_vars {
        (None, None) => NOT_SET.to_owned(),
        (None, Some(end)) => format!("end_date={}", sanitize(end)),
        (Some(start), None) => format!("start_date={}", sanitize(start)),
        (Some(start), Some(end)) => format!("{} to {}", sanitize(start), sanitize(end)),
    }
}

/// The resolved placement, mode and selection, then the selector files.
#[must_use]
pub fn render_run_context(facts: &RunContextFacts, style: CliStyle) -> String {
    let mut warehouse: String = facts.warehouse.as_ref().map_or_else(
        || NOT_SET.to_owned(),
        |(warehouse, source)| format!("{} ({source})", sanitize(warehouse)),
    );
    for NamedWarehouseText {
        owner,
        name,
        placement,
    } in &facts.job_warehouses
    {
        let (job, name) = (sanitize(owner), sanitize(name));
        warehouse.push_str(&match placement {
            WarehousePlacement::Applied(job_warehouse) => format!(
                "; nodes of job {job} on {} ({name})",
                sanitize(job_warehouse)
            ),
            WarehousePlacement::NotApplied(reason) => format!(
                "; warehouse {name} of job {job} not applied: {}",
                sanitize(reason)
            ),
        });
    }
    let rows: Vec<(String, String)> = [
        ("command", sanitize(&facts.command)),
        ("run_id", display_value(facts.run_id.as_deref())),
        ("target", display_value(facts.target.as_deref())),
        ("database", display_value(facts.database.as_deref())),
        ("schema", display_value(facts.schema.as_deref())),
        ("warehouse", warehouse),
        (
            "concurrency",
            format!("{} configured limit", facts.concurrency),
        ),
        ("full_refresh", full_refresh(facts)),
        ("run_tests", run_tests(facts)),
        (
            "selected",
            format!(
                "{} of {} build resources",
                format_thousands(facts.selected_count as i128),
                format_thousands(facts.total_count as i128)
            ),
        ),
        ("date vars", date_vars(facts)),
    ]
    .into_iter()
    .map(|(label, value)| (label.to_owned(), value))
    .collect();
    let mut document: CliDocument = CliDocument::new(style);
    document.header("Execution", None);
    document.fields(&rows, Some(CONTEXT_LABEL_WIDTH));
    if !facts.selector_files.is_empty() {
        document.lines.push(String::new());
        document.header("Selection files", None);
        for file in &facts.selector_files {
            let noun: &str = if file.selector_count == 1 {
                "selector"
            } else {
                "selectors"
            };
            document.fields(
                &[(
                    "selector_file".to_owned(),
                    format!(
                        "{} ({} {noun})",
                        sanitize(&file.path),
                        format_thousands(file.selector_count as i128)
                    ),
                )],
                Some(CONTEXT_LABEL_WIDTH),
            );
        }
    }
    document.lines.push(String::new());
    document.render(true)
}
