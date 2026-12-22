//! Display the host's typed run records without changing their JSON representation.
use crate::person_login::types::{DetailsFor, RunViews};
use chrono::{DateTime, Utc};
use dagnet_server::runs::types::FamilyMember;

/// The runs as a table, newest first, or a line saying there are none.
pub(crate) fn runs_table<V: RunViews>(runs: &[V::Run]) -> String {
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
            run.run_id(),
            status::<V>(run),
            job::<V>(run),
            moment(V::queued_at(run)),
            took::<V>(run),
        ));
    }
    table
}

/// One run's status, times and reason, its related runs, root failures and failed nodes, and where to read its output.
pub(crate) fn run_details<V: RunViews>(program: &str, details: &DetailsFor<V>) -> String {
    let run = &details.run;
    let mut text = format!(
        "Run {}  {}  {}\n",
        run.run_id(),
        status::<V>(run),
        job::<V>(run)
    );
    text.push_str(&format!("Queued {}", moment(V::queued_at(run))));
    if let Some(started) = V::started_at(run) {
        text.push_str(&format!("  started {}", moment(started)));
    }
    if let Some(ended) = V::ended_at(run) {
        text.push_str(&format!("  ended {}", moment(ended)));
    }
    text.push_str(&format!("  took {}\n", took::<V>(run)));
    if let Some(reason) = V::status_reason(run) {
        text.push_str(&format!("Reason: {reason}\n"));
    }
    if !details.related.is_empty() {
        text.push_str("\nRelated runs:\n");
        for related in &details.related {
            text.push_str(&format!(
                "  {}  {:<12}  {}\n",
                related.run_id(),
                status::<V>(related),
                job::<V>(related)
            ));
        }
    }
    if !details.root_failures.is_empty() {
        text.push_str("\nRoot failures:\n");
        for failure in &details.root_failures {
            let (key, node, count) = V::root(failure);
            text.push_str(&format!(
                "  {}  {}  held back {} nodes\n",
                key,
                node.unwrap_or("before any node"),
                count
            ));
        }
    }
    let failed: Vec<&str> = details.nodes.iter().filter_map(V::failed_key).collect();
    if !failed.is_empty() {
        text.push_str("\nFailed nodes:\n");
        for node in &failed {
            text.push_str(&format!("  {node}\n"));
            let error = details
                .errors
                .iter()
                .map(V::error)
                .find(|(key, _)| key == node);
            if let Some(message) = error.and_then(|(_, message)| message) {
                for line in message.lines() {
                    text.push_str(&format!("    {line}\n"));
                }
            }
        }
    }
    if let Some(withheld) = &details.errors_withheld {
        text.push_str(&format!("Error text withheld: {withheld}\n"));
    }
    text.push_str(&format!("\nOutput: {program} logs {}", run.run_id()));
    if let Some(node) = failed.first() {
        text.push_str(&format!(" --node {node}"));
    }
    text.push('\n');
    text
}

/// The run's status as the API writes it, such as `failed`.
fn status<V: RunViews>(run: &V::Run) -> String {
    serde_json::to_string(&run.status())
        .map_or_else(|_| String::new(), |text| text.trim_matches('"').to_owned())
}

fn job<V: RunViews>(run: &V::Run) -> String {
    match V::job(run) {
        Some(job) if run.is_group() => format!("{job} (group)"),
        Some(job) => job.to_owned(),
        None if V::is_adhoc(run) => "ad hoc".into(),
        None => "-".into(),
    }
}

fn moment(at: DateTime<Utc>) -> String {
    at.format("%Y-%m-%d %H:%M:%S").to_string()
}

/// How long the run took, or has taken so far, as hours, minutes and seconds.
fn took<V: RunViews>(run: &V::Run) -> String {
    let Some(started) = V::started_at(run) else {
        return "-".into();
    };
    let seconds = (V::ended_at(run).unwrap_or_else(Utc::now) - started)
        .num_seconds()
        .max(0);
    match seconds {
        0..60 => format!("{seconds}s"),
        60..3600 => format!("{}m {}s", seconds / 60, seconds % 60),
        _ => format!("{}h {}m", seconds / 3600, seconds % 3600 / 60),
    }
}
