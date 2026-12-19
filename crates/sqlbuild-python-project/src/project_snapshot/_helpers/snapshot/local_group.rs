//! A local build of one job group, split as its server run splits it: each member its own build, in order, starting from how the members it waits for ended.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use pyo3::exceptions::{PyOSError, PyValueError};
use pyo3::prelude::{PyResult, Python};
use serde_json::Value;
use sqlbuild_cli::adhoc::main::local_group_build::local_group_build;
use sqlbuild_orchestration::declarations::main::definitions::snapshot_definitions::snapshot_definitions;
use sqlbuild_orchestration::group_outcomes::models::{
    LocalGroupRun, LocalMemberEnd, LocalMemberStart, LocalNodeResult, UpstreamOutcome,
};
use sqlbuild_orchestration::runs::main::execution::intended_roots::intended_roots;
use sqlbuild_orchestration::runs::main::execution::local_member_order::local_member_order;
use sqlbuild_orchestration::runs::main::execution::local_member_start::local_member_start;
use sqlbuild_orchestration::runs::main::execution::run_verdict::run_verdict;
use sqlbuild_orchestration::runs::main::requests::published_planner_inputs::published_planner_inputs;
use sqlbuild_orchestration::runs::models::{NodeOutcome, RunOutcome, RunStatus};
use sqlbuild_orchestration::runs::types::JobGroupBuild;
use sqlbuild_orchestration::snapshots::models::SnapshotInput;
use sqlbuild_python_base::native_host::main::write_console::write_console;

use crate::project_snapshot::models::LocalMemberBuild;

/// The flags that write a build's JSON document, which each member writes to its own file instead.
const JSON_OUTPUT_FLAG: &str = "--json-output";
/// The flag that names what a build selects.
const SELECT_FLAG: &str = "--select";

/// Build the group `select` names alone, as its server run builds it, running each member's command with `run_member`; `None` when the selection is not one group, which builds as one build.
pub(crate) fn run_group(
    py: Python<'_>,
    (argv, (select, exclude)): (&[String], (&[String], &[String])),
    input: &SnapshotInput,
    run_member: &dyn Fn(Vec<String>, LocalMemberBuild) -> PyResult<i32>,
) -> PyResult<Option<i32>> {
    let ([token], Ok(definitions)) = (select, snapshot_definitions(input)) else {
        return Ok(None);
    };
    let (resources, jobs) = published_planner_inputs(&input.nodes, definitions.clone());
    let selections: BTreeMap<String, BTreeSet<String>> = jobs.selections.clone();
    let mut command: Vec<String> = vec!["build".into(), SELECT_FLAG.into(), token.clone()];
    for excluded in exclude {
        command.extend(["--exclude".into(), excluded.clone()]);
    }
    let Ok(Some(JobGroupBuild::Members(group, members))) =
        local_group_build((resources, jobs), &command)
    else {
        return Ok(None);
    };
    let tokens: BTreeMap<String, String> = members
        .into_iter()
        .filter_map(|(member, argv)| Some((member, selected_token(&argv)?)))
        .collect();
    let mut run = LocalGroupRun {
        definition: definitions.groups[&group].clone(),
        ended: BTreeMap::new(),
    };
    let order: Vec<String> = local_member_order(&run.definition)
        .into_iter()
        .filter(|member| tokens.contains_key(member))
        .collect();
    let line = |text: String| write_console(py, "stdout", &format!("{text}\n"));
    line(format!(
        "Building job group {group}: {} members, one at a time",
        order.len()
    ))?;
    for (index, member) in order.iter().enumerate() {
        let selection: BTreeSet<String> = selections.get(member).cloned().unwrap_or_default();
        line(format!("\nMember {}/{}: {member}", index + 1, order.len()))?;
        let end: LocalMemberEnd = match local_member_start(&run, member) {
            LocalMemberStart::Skip { reason, cause } => {
                line(format!("  {member} {reason}"))?;
                skipped(&selection, cause)
            }
            LocalMemberStart::Run { upstream } => {
                let output: PathBuf = std::env::temp_dir()
                    .join(format!("sqb-group-{}-{member}.json", std::process::id()));
                let member_argv = member_argv(argv, (token, &tokens[member]), &output);
                let build = LocalMemberBuild {
                    upstream: upstream.clone(),
                    selection,
                };
                let code: i32 = run_member(member_argv, build)?;
                let end = ended(&output, &upstream, code)?;
                let _ = std::fs::remove_file(&output);
                end
            }
        };
        line(format!("Member {member}: {}", status_word(end.status)))?;
        run.ended.insert(member.clone(), end);
    }
    let statuses: Vec<RunStatus> = run.ended.values().map(|end| end.status).collect();
    let succeeded: bool = statuses
        .iter()
        .all(|status| matches!(status, RunStatus::Success | RunStatus::Warn));
    let word: &str = if !succeeded {
        "failed"
    } else if statuses.contains(&RunStatus::Warn) {
        "warn"
    } else {
        "success"
    };
    line(format!("\nJob group {group}: {word}"))?;
    Ok(Some(i32::from(!succeeded)))
}

/// `argv` building one member: the group's selector token replaced by the member's, and its JSON document written to `output`.
fn member_argv(argv: &[String], (token, member): (&str, &str), output: &Path) -> Vec<String> {
    let mut replaced: bool = false;
    let mut skip_next: bool = false;
    let mut result: Vec<String> = Vec::with_capacity(argv.len() + 2);
    for argument in argv {
        if std::mem::take(&mut skip_next) {
            continue;
        }
        if argument == JSON_OUTPUT_FLAG {
            skip_next = true;
            continue;
        }
        if argument.starts_with(&format!("{JSON_OUTPUT_FLAG}=")) {
            continue;
        }
        let swapped = (!replaced)
            .then(|| match argument.strip_suffix(token) {
                Some("") => Some(member.to_owned()),
                Some(flag) if flag.ends_with('=') => Some(format!("{flag}{member}")),
                _ => None,
            })
            .flatten();
        replaced |= swapped.is_some();
        result.push(swapped.unwrap_or_else(|| argument.clone()));
    }
    result.extend([JSON_OUTPUT_FLAG.to_owned(), output.display().to_string()]);
    result
}

/// A member the group skipped: each node it selects skipped because of `cause`.
fn skipped(selection: &BTreeSet<String>, cause: Option<String>) -> LocalMemberEnd {
    LocalMemberEnd {
        status: RunStatus::Skipped,
        nodes: selection
            .iter()
            .filter(|key| !key.starts_with("audit:"))
            .map(|key| LocalNodeResult {
                key: key.clone(),
                status: NodeOutcome::Skipped.as_str().to_owned(),
                skipped_because_of: cause.clone(),
                soft_skip: false,
            })
            .collect(),
    }
}

/// How a member's build ended, from the JSON document it wrote to `output` and its exit `code`, judged as a server judges a member's run.
fn ended(output: &Path, upstream: &[UpstreamOutcome], code: i32) -> PyResult<LocalMemberEnd> {
    let document: Option<Value> = match std::fs::read_to_string(output) {
        Ok(text) => Some(
            serde_json::from_str(&text)
                .map_err(|error| PyValueError::new_err(format!("member build output: {error}")))?,
        ),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(PyOSError::new_err(error.to_string())),
    };
    let nodes: Vec<LocalNodeResult> = document
        .as_ref()
        .and_then(|document| document.get("assets"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|asset| {
            let text = |field: &str| asset.get(field).and_then(Value::as_str);
            Some(LocalNodeResult {
                key: format!("{}:{}", text("kind")?, text("name")?),
                status: text("status")?.to_owned(),
                skipped_because_of: text("skipped_because_of").map(str::to_owned),
                soft_skip: text("skip_mode") == Some("soft"),
            })
        })
        .collect();
    let outcomes: BTreeMap<String, (NodeOutcome, Option<String>)> = nodes
        .iter()
        .filter_map(|node| {
            let outcome: NodeOutcome = node_outcome(&node.status)?;
            Some((node.key.clone(), (outcome, node.skipped_because_of.clone())))
        })
        .collect();
    let status: RunStatus = match run_verdict(&outcomes, &intended_roots(upstream)).0 {
        _ if document.is_none() => RunStatus::Failed,
        RunOutcome::Success if code != 0 => RunStatus::Failed,
        RunOutcome::Success if warned(document.as_ref()) => RunStatus::Warn,
        RunOutcome::Success => RunStatus::Success,
        RunOutcome::Warn => RunStatus::Warn,
        _ if outcomes
            .values()
            .all(|(outcome, _)| *outcome != NodeOutcome::Failed)
            && code == 0 =>
        {
            RunStatus::Blocked
        }
        _ => RunStatus::Failed,
    };
    Ok(LocalMemberEnd { status, nodes })
}

/// Whether the build's nodes, SQL unit tests or audits warned, as a server member's audit and test rows count toward its outcome.
fn warned(document: Option<&Value>) -> bool {
    let Some(summary) = document.and_then(|document| document.get("summary")) else {
        return false;
    };
    ["nodes", "tests", "audits"].iter().any(|part| {
        summary
            .pointer(&format!("/{part}/warn_count"))
            .and_then(Value::as_u64)
            .is_some_and(|count| count > 0)
    })
}

fn status_word(status: RunStatus) -> &'static str {
    match status {
        RunStatus::Success => "success",
        RunStatus::Warn => "warn",
        RunStatus::Skipped => "skipped",
        RunStatus::Blocked => "blocked",
        _ => "failed",
    }
}

/// The token a member's command selects, the value after its `--select`.
fn selected_token(argv: &[String]) -> Option<String> {
    let at: usize = argv.iter().position(|argument| argument == SELECT_FLAG)?;
    argv.get(at + 1).cloned()
}

/// The node outcome a build's JSON document names `status`; none for a status no outcome has.
fn node_outcome(status: &str) -> Option<NodeOutcome> {
    [
        NodeOutcome::Success,
        NodeOutcome::Warn,
        NodeOutcome::Failed,
        NodeOutcome::Skipped,
        NodeOutcome::Cancelled,
        NodeOutcome::NotRun,
    ]
    .into_iter()
    .find(|outcome| outcome.as_str() == status)
}
