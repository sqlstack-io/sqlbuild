//! How `sqb runs` and `sqb logs` print runs and output for a person: one run a line, then a run's details, then output lines as printed.

use chrono::{DateTime, Utc};
use dagnet_server::run_output::models::OutputRow;
use sqlbuild_orchestration::runs::models::{RunKind, RunRecord};

use crate::person_login::constants::FAILED_NODE;
use crate::person_login::models::RunViews;
use dagnet_commands::person_login::types::DetailsFor;

/// The runs as a table, newest first, or a line saying there are none.
pub(crate) fn runs_table(runs: &[RunRecord]) -> String {
    if runs.is_empty() {
        return "No runs match.\n".into();
    }
    let mut table = format!(
        "{:<36}  {:<12}  {:<28}  {:<19}  {}\n",
        "RUN ID", "STATUS", "JOB", "QUEUED (UTC)", "TOOK"
    );
    for run in runs {
        table.push_str(&format!(
            "{:<36}  {:<12}  {:<28}  {:<19}  {}\n",
            run.run_id,
            status(run),
            job(run),
            moment(run.queued_at),
            took(run),
        ));
    }
    table
}

/// One run's status, times and reason, its related runs, root failures and failed nodes, and where to read its output.
pub(crate) fn run_details(details: &DetailsFor<RunViews>) -> String {
    let run = &details.run;
    let mut text = format!("Run {}  {}  {}\n", run.run_id, status(run), job(run));
    text.push_str(&format!("Queued {}", moment(run.queued_at)));
    if let Some(started) = run.started_at {
        text.push_str(&format!("  started {}", moment(started)));
    }
    if let Some(ended) = run.ended_at {
        text.push_str(&format!("  ended {}", moment(ended)));
    }
    text.push_str(&format!("  took {}\n", took(run)));
    if let Some(reason) = &run.status_reason {
        text.push_str(&format!("Reason: {reason}\n"));
    }
    if !details.related.is_empty() {
        text.push_str("\nRelated runs:\n");
        for related in &details.related {
            text.push_str(&format!(
                "  {}  {:<12}  {}\n",
                related.run_id,
                status(related),
                job(related)
            ));
        }
    }
    if !details.root_failures.is_empty() {
        text.push_str("\nRoot failures:\n");
        for failure in &details.root_failures {
            text.push_str(&format!(
                "  {}  {}  held back {} nodes\n",
                failure.job_key,
                failure.node_key.as_deref().unwrap_or("before any node"),
                failure.blocked_node_count
            ));
        }
    }
    let failed: Vec<&str> = details
        .nodes
        .iter()
        .filter(|node| node.status == FAILED_NODE)
        .map(|node| node.node_key.as_str())
        .collect();
    if !failed.is_empty() {
        text.push_str("\nFailed nodes:\n");
        for node in &failed {
            text.push_str(&format!("  {node}\n"));
            let error = details.errors.iter().find(|error| error.node_key == *node);
            if let Some(message) = error.and_then(|error| error.message.as_deref()) {
                for line in message.lines() {
                    text.push_str(&format!("    {line}\n"));
                }
            }
        }
    }
    if let Some(withheld) = &details.errors_withheld {
        text.push_str(&format!("Error text withheld: {withheld}\n"));
    }
    text.push_str(&format!("\nOutput: sqb logs {}", run.run_id));
    if let Some(node) = failed.first() {
        text.push_str(&format!(" --node {node}"));
    }
    text.push('\n');
    text
}

/// An output row as printed, a folded row as its sample and how many lines it stands for.
pub(crate) fn output_row(row: &OutputRow) -> String {
    match row {
        OutputRow::Line { line } => format!("{}\n", line.text),
        OutputRow::Similar { count, sample, .. } => {
            format!("{}  ({count} similar lines)\n", sample.text)
        }
    }
}

/// The run's status as the API writes it, such as `failed`.
fn status(run: &RunRecord) -> String {
    serde_json::to_string(&run.status)
        .map_or_else(|_| String::new(), |text| text.trim_matches('"').to_owned())
}

fn job(run: &RunRecord) -> String {
    match (&run.job_key, run.kind) {
        (Some(job), RunKind::JobGroup) => format!("{job} (group)"),
        (Some(job), _) => job.clone(),
        (None, RunKind::Adhoc) => "ad hoc".into(),
        (None, _) => "-".into(),
    }
}

fn moment(at: DateTime<Utc>) -> String {
    at.format("%Y-%m-%d %H:%M:%S").to_string()
}

/// How long the run took, or has taken so far, as hours, minutes and seconds.
fn took(run: &RunRecord) -> String {
    let Some(started) = run.started_at else {
        return "-".into();
    };
    let seconds = (run.ended_at.unwrap_or_else(Utc::now) - started)
        .num_seconds()
        .max(0);
    match seconds {
        0..60 => format!("{seconds}s"),
        60..3600 => format!("{}m {}s", seconds / 60, seconds % 60),
        _ => format!("{}h {}m", seconds / 3600, seconds % 3600 / 60),
    }
}
