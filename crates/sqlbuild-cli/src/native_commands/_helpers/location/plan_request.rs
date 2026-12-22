//! The `sqb plan` a location's runtime runs for a frozen request, and the document it answers with.

use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;

use dagnet_store::store::errors::ControlError;
use serde_json::Value;
use sqlbuild_analysis::job_settings::main::given_setting_names::given_setting_names;
use sqlbuild_orchestration::runs::models::{PinnedJob, RunCommand};
use tokio::sync::{mpsc, oneshot};

use crate::argv::main::accepted_settings_arguments::accepted_settings_arguments;
use crate::native_commands::_helpers::command::terminal::write_output;
use crate::native_commands::_helpers::location::execution::{
    plan_error, plan_failure, without_diffs,
};
use crate::native_commands::_helpers::location::plan_document::plan_document;
use crate::native_commands::constants::{
    AUDIT_KIND, CHANGED_SETTING, LOAD_KIND, MODEL_KIND, SINK_KIND,
};
use crate::native_commands::constants::{PLAN_COMMAND, PLAN_NOT_PRODUCED};
use crate::native_commands::models::{LocationPlanRequest, LocationRuntimeRequest, LocationServe};
use crate::native_commands::types::LocationPlan;
use dagnet_commands::argv::models::Stream;

/// The command line a location's runtime plans a frozen request with: `sqb plan` for a build, else the clone or janitor command it previews; its node names travel beside it.
pub(crate) fn plan_arguments(
    options: &LocationServe,
    (settings, previews): (&BTreeMap<String, Value>, RunCommand),
) -> Result<Vec<String>, String> {
    let (verb, target_flag, machine_output): (&str, &str, &[&str]) = match previews {
        RunCommand::Clone => (previews.as_str(), "--to", &[]),
        RunCommand::Janitor => (previews.as_str(), "--target", &["--json"]),
        _ => (PLAN_COMMAND, "--target", &["--json"]),
    };
    let mut argv: Vec<String> = vec![
        "--project-dir".into(),
        options.project_dir.to_string_lossy().into_owned(),
        verb.into(),
        target_flag.into(),
        options.target.clone(),
    ];
    argv.extend(machine_output.iter().map(|flag| (*flag).to_owned()));
    argv.push("--no-color".into());
    argv.extend(accepted_settings_arguments(verb, settings)?);
    Ok(argv)
}

/// Whether a plan shows what changed, so it reads the copy's consumption: `--changed`, or else a pinned job's `changed`.
pub(crate) fn plans_changes(
    settings: &BTreeMap<String, Value>,
    jobs: &BTreeMap<String, PinnedJob>,
) -> bool {
    let changed: Option<&Value> = settings.get(CHANGED_SETTING).or_else(|| {
        jobs.values()
            .find_map(|job| job.settings.get(CHANGED_SETTING))
    });
    changed.is_some_and(|changed| !matches!(changed, Value::Null | Value::Bool(false)))
}

/// Every setting a plan request's command gives, `settings`, each of its variables on its own, and the rest of `given` together, and [`plans_changes`].
pub(crate) fn given_and_changes(
    (settings, given): (&BTreeMap<String, Value>, &BTreeSet<String>),
    jobs: &BTreeMap<String, PinnedJob>,
) -> (BTreeSet<String>, bool) {
    let mut all: BTreeSet<String> = given_setting_names(settings);
    all.extend(
        given
            .iter()
            .filter(|name| !settings.contains_key(*name))
            .cloned(),
    );
    (all, plans_changes(settings, jobs))
}

/// The node names of a frozen selection, each selected as `--select <name>` would, less each sink whose model it also holds, which the model's name selects back as a worker's `frozen_sinks` does, then `job:<name>` for each pinned job.
pub(crate) fn selected_names(
    selection: &BTreeSet<String>,
    jobs: &BTreeMap<String, PinnedJob>,
) -> Result<Vec<String>, String> {
    let covered = |key: &&String| match key.split_once(':') {
        Some((SINK_KIND, name)) => name
            .split_once('.')
            .is_some_and(|(model, _)| selection.contains(&format!("{MODEL_KIND}:{model}"))),
        _ => false,
    };
    let mut names: Vec<String> = selection
        .iter()
        .filter(|key| !covered(key))
        .map(|key| selected_name(key))
        .collect::<Result<_, _>>()?;
    names.extend(jobs.keys().map(|job| format!("job:{job}")));
    Ok(names)
}

/// The name of one frozen node key, such as `model:orders`; a load or sink keeps its key, since its bare name selects nothing, and an audit is `audit:` and its name, without the target an attached audit's key adds.
fn selected_name(key: &str) -> Result<String, String> {
    match key.split_once(':') {
        Some((LOAD_KIND | SINK_KIND, _)) => Ok(key.to_owned()),
        Some((AUDIT_KIND, name)) => Ok(format!(
            "{AUDIT_KIND}:{}",
            name.split(':').next().unwrap_or(name)
        )),
        Some((_, name)) => Ok(name.to_owned()),
        None => Err("the plan request names an invalid node".to_owned()),
    }
}

/// Ask the runtime for the plan, passing each step it reports to `on_step`; its output becomes the plan document, a failure the report it gave.
pub(crate) async fn run_plan(
    runtime: &mpsc::Sender<LocationRuntimeRequest>,
    request: Value,
    on_step: impl Fn(&Value),
    stopped: impl Future<Output = Result<(), ControlError>>,
) -> Result<Option<LocationPlan>, ControlError> {
    Ok(runtime_reply(runtime, request, on_step, stopped)
        .await?
        .map(|reply| {
            reply.map_or_else(
                || without_diffs(plan_failure(PLAN_NOT_PRODUCED)),
                |reply| reply_plan(&reply),
            )
        }))
}

/// Send a plan `request` to the runtime and wait for its reply, passing each `plan_progress` line it writes first to `on_progress`; `None` when stopped first, and an empty reply when the runtime failed.
async fn runtime_reply(
    runtime: &mpsc::Sender<LocationRuntimeRequest>,
    request: Value,
    on_progress: impl Fn(&Value),
    stopped: impl Future<Output = Result<(), ControlError>>,
) -> Result<Option<Option<Value>>, ControlError> {
    let (reply, answer) = oneshot::channel();
    let (progress, mut reported) = mpsc::unbounded_channel();
    runtime
        .send(LocationRuntimeRequest::Plan(LocationPlanRequest {
            request,
            reply,
            progress,
        }))
        .await
        .map_err(|_| ControlError::Invalid("location compiler stopped".into()))?;
    tokio::pin!(stopped);
    tokio::pin!(answer);
    let answer = loop {
        tokio::select! {
            biased;
            result = &mut stopped => { result?; return Ok(None); },
            Some(step) = reported.recv() => on_progress(&step),
            answer = &mut answer => break answer,
        }
    };
    Ok(Some(match answer {
        Ok(Ok(reply)) => Some(reply),
        Ok(Err(error)) => {
            drop(write_output(&[(
                Stream::Stderr,
                &format!("Location plan failed: {error}\n"),
            )]));
            None
        }
        Err(_) => None,
    }))
}

/// The plan document of one plan reply from the runtime: its output, or the failure it reported.
pub(crate) fn reply_plan(reply: &Value) -> LocationPlan {
    match (reply["output"].as_str(), reply["exit_code"].as_i64()) {
        (Some(output), Some(code)) => plan_document(output.as_bytes(), matches!(code, 0 | 1)),
        _ if reply["failed"].is_object() => without_diffs(plan_error(&reply["failed"])),
        _ => without_diffs(plan_failure(PLAN_NOT_PRODUCED)),
    }
}

/// Ask the runtime for a group plan of `members` requests in one call, passing each member it starts and each of its steps to `on_progress`; each member's plan in order, or `None` when stopped first. A runtime failure fails every member with its report.
pub(crate) async fn run_group_plan(
    runtime: &mpsc::Sender<LocationRuntimeRequest>,
    request: Value,
    (members, on_progress): (usize, impl Fn(&Value)),
    stopped: impl Future<Output = Result<(), ControlError>>,
) -> Result<Option<Vec<LocationPlan>>, ControlError> {
    Ok(runtime_reply(runtime, request, on_progress, stopped)
        .await?
        .map(|reply| {
            let reply: Value = reply.unwrap_or_default();
            match reply["members"].as_array() {
                Some(replies) if replies.len() == members => {
                    replies.iter().map(reply_plan).collect()
                }
                _ if reply["failed"].is_object() => {
                    vec![without_diffs(plan_error(&reply["failed"])); members]
                }
                _ => vec![without_diffs(plan_failure(PLAN_NOT_PRODUCED)); members],
            }
        }))
}
