//! Person authority covers the effective frozen execution, including sensitive group children.

use std::collections::BTreeSet;

use uuid::Uuid;

use crate::authorization::main::decisions::decide_person_scopes::decide_person_scopes;
use crate::authorization::main::decisions::denial_detail::with_denial_detail;
use crate::authorization::models::Action;
use crate::authorization::types::PermissionScope;
use crate::run_core::runs::models::RunKind;
use crate::runs::_helpers::lifecycle::pinned_jobs::{
    applied_settings, applying_jobs, gives_build_settings,
};
use crate::runs::_helpers::requests::job::frozen_group_children;
use crate::runs::constants::VARS_SETTING;
use crate::runs::models::{RunCommand, RunRequest};
use crate::runs::types::ExecutionScope;
use dagnet_auth::access::main::decisions::authorize_person::authorize_person;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// Settings that override incremental windows; any of them rewrites history.
const CURSOR_SETTINGS: [&str; 6] = [
    "start_cursor",
    "end_cursor",
    "start_cursor_ts",
    "end_cursor_ts",
    "start_cursor_int",
    "end_cursor_int",
];

/// Settings that ask for source loads beyond a plain build's automatic ones; the `load` verb sets `load_sources`.
const EXPLICIT_LOAD_SETTINGS: [&str; 2] = ["load_sources", "reload"];

/// Confirmations of destructive changes an ad-hoc command may set; a published job's authored settings keep job.run.
const ADHOC_DESTRUCTIVE_SETTINGS: [&str; 5] = [
    "allow_snapshot_full_refresh",
    "allow_snapshot_schema_change",
    "allow_table_type_downgrade",
    "allow_retention_decrease",
    "allow_type_change_rebuild",
];

pub(crate) async fn authorize_execution(
    mut transaction: ControlTransaction,
    (context, credentials): (&AuditContext, Uuid),
    (request, action): (&RunRequest, Action),
) -> Result<(ControlTransaction, AuditContext), ControlError> {
    let mut executions = vec![request.clone()];
    if request.kind == RunKind::JobGroup {
        (transaction, executions) = frozen_group_children(transaction, request).await?;
    }
    let mut context = context.clone();
    for (scope, job) in execution_scopes(request, &executions, action) {
        (transaction, context) = authorize_person(
            transaction,
            (&context, credentials),
            &scope,
            DefaultRole::None,
        )
        .await
        .map_err(|error| match (error, &job) {
            (
                ControlError::Denied {
                    reason,
                    decision_id,
                },
                Some(job),
            ) => ControlError::Denied {
                reason: job_denial(job, &reason),
                decision_id,
            },
            (error, _) => error,
        })?;
    }
    Ok((transaction, context))
}

/// Why a person may not launch an ad-hoc build that names runs but goes beyond rerunning them: `reason`, then how.
pub(in crate::runs) fn beyond_rerun_denial(reason: &str, beyond: &str) -> String {
    with_denial_detail(
        reason,
        &format!("run.rerun covers only a build of the runs it names, and {beyond}"),
    )
}

/// Why a person may not apply a pinned job's settings: `reason`, naming the job and the permission.
pub(in crate::runs) fn job_denial(job: &str, reason: &str) -> String {
    with_denial_detail(
        reason,
        &format!("applying job {job}'s settings needs job.run, as running the job does"),
    )
}

/// Every scope `action` on `request` needs, in check order, each with the pinned job it applies for; pure, so a dry run decides the same scopes without auditing. A person's build, an ad-hoc run or a run of named jobs it froze, needs an ad-hoc launch's scopes for each of `executions` whenever it is launched again, and rerunning one through the rerun API also needs run.adhoc, and a person rerunning a job run under run.adhoc alone also needs job.run, as applying the job's settings does.
pub(crate) fn execution_scopes(
    request: &RunRequest,
    executions: &[RunRequest],
    action: Action,
) -> Vec<ExecutionScope> {
    let nodes: BTreeSet<String> = if request.person_build() {
        request
            .selection
            .union(&request.write_set)
            .cloned()
            .collect()
    } else {
        executions
            .iter()
            .flat_map(|run| run.write_set.iter().cloned())
            .collect()
    };
    let launches = matches!(action, Action::JobRun | Action::RunRerun | Action::RunAdhoc);
    let adhoc = executions.iter().any(RunRequest::person_build);
    let scope = |action: Action, nodes: BTreeSet<String>| PermissionScope {
        action,
        location_id: Some(request.location_id),
        target: Some(request.target.clone()),
        nodes,
    };
    let mut scopes: Vec<ExecutionScope> = vec![(scope(action, nodes.clone()), None)];
    if action == Action::RunRerun && adhoc && request.rerun_of_run_id.is_some() {
        scopes.push((scope(Action::RunAdhoc, nodes.clone()), None));
    }
    if action == Action::RunAdhoc
        && !adhoc
        && request.rerun_of_run_id.is_some()
        && let Some(job) = &request.job_key
    {
        scopes.push((scope(Action::JobRun, nodes.clone()), Some(job.clone())));
    }
    if launches && adhoc {
        for run in executions {
            for (name, job) in applying_jobs(run) {
                let mut held: BTreeSet<String> = job.selection.clone();
                if gives_build_settings(run, job) {
                    held.extend(nodes.iter().cloned());
                }
                scopes.push((scope(Action::JobRun, held), Some(name.clone())));
            }
        }
    }
    let mut actions: Vec<Action> = Vec::new();
    if launches && rewrites_history(request, executions) {
        actions.push(Action::RunRewriteHistory);
    }
    if launches && adhoc && request.settings.contains_key("warehouse") {
        actions.push(Action::RunWarehouse);
    }
    if launches && adhoc && request.settings.contains_key(VARS_SETTING) {
        actions.push(Action::RunVars);
    }
    if launches && request.priority > 0 {
        actions.push(Action::RunPrioritise);
    }
    scopes.extend(
        actions
            .into_iter()
            .map(|action| (scope(action, nodes.clone()), None)),
    );
    let loaded: BTreeSet<String> = executions.iter().flat_map(explicitly_loaded).collect();
    if launches && adhoc && !loaded.is_empty() {
        scopes.push((scope(Action::RunLoad, loaded), None));
    }
    let command_action = match request.command {
        RunCommand::Clone => Some(Action::RunClone),
        RunCommand::Janitor => Some(Action::RunJanitor),
        _ => None,
    };
    if let Some(command_action) = command_action.filter(|_| launches && adhoc) {
        scopes.push((scope(command_action, nodes), None));
    }
    scopes
}

/// The sources an ad-hoc `--load`, `--reload` or `load`, typed or from a pinned job, writes; a plain build's automatic loads need only `run.adhoc`.
fn explicitly_loaded(request: &RunRequest) -> BTreeSet<String> {
    let applied = applied_settings(request);
    let explicit = EXPLICIT_LOAD_SETTINGS
        .iter()
        .any(|name| applied.get(*name).and_then(serde_json::Value::as_bool) == Some(true));
    if !explicit {
        return BTreeSet::new();
    }
    request
        .write_set
        .iter()
        .filter(|key| key.starts_with("source:"))
        .cloned()
        .collect()
}

/// A window, a full refresh, a cursor setting or, on a person's build, an ad-hoc destructive flag on any of `executions`, typed or from its pinned jobs.
pub(in crate::runs) fn rewrites_history(request: &RunRequest, executions: &[RunRequest]) -> bool {
    if request.window.is_some() {
        return true;
    }
    for run in executions {
        let mut names: Vec<&str> = vec!["full_refresh"];
        if run.person_build() {
            names.extend(ADHOC_DESTRUCTIVE_SETTINGS);
        }
        let settings = applied_settings(run);
        let enabled = names
            .iter()
            .any(|name| settings.get(*name).and_then(serde_json::Value::as_bool) == Some(true));
        let cursor = CURSOR_SETTINGS
            .iter()
            .any(|name| settings.contains_key(*name));
        if enabled || cursor {
            return true;
        }
    }
    false
}

/// A person's authority to cancel run `run_id`, which also covers confirming its statements stopped; a missing run still needs run.cancel somewhere before it reads as missing.
pub(crate) async fn authorize_run_cancel(
    transaction: ControlTransaction,
    credentials: (&AuditContext, Uuid),
    run_id: Uuid,
) -> Result<(ControlTransaction, AuditContext), ControlError> {
    let (transaction, rows) = query(
        transaction,
        "SELECT request_json FROM {prefix}runs WHERE run_id=$1",
        vec![Parameter::Id(run_id)],
    )
    .await?;
    let Some(row) = rows.into_iter().next() else {
        authorize_person(
            transaction,
            credentials,
            &PermissionScope::action(Action::RunCancel, None),
            DefaultRole::None,
        )
        .await?;
        return Err(ControlError::Invalid("run does not exist".into()));
    };
    let frozen: RunRequest = serde_json::from_value(row["request_json"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    authorize_execution(transaction, credentials, (&frozen, Action::RunCancel)).await
}

/// Check the batch together. Only the first refused execution needs to record a denial audit.
pub(crate) async fn authorize_executions(
    mut transaction: ControlTransaction,
    (context, credentials): (&AuditContext, Uuid),
    (resumed, action): (&[RunRequest], Action),
) -> Result<ControlTransaction, ControlError> {
    for batch in resumed.chunk_by(|left, right| left.target == right.target) {
        let mut scopes: Vec<PermissionScope> = Vec::new();
        let mut owners: Vec<&RunRequest> = Vec::new();
        for next in batch {
            for (scope, _) in execution_scopes(next, std::slice::from_ref(next), action) {
                scopes.push(scope);
                owners.push(next);
            }
        }
        let decisions;
        (transaction, decisions) =
            decide_person_scopes(transaction, credentials, (&batch[0].target, &scopes)).await?;
        let denied = decisions.map_or(Some(0), |results| results.iter().position(Option::is_some));
        if let Some(index) = denied {
            transaction =
                authorize_execution(transaction, (context, credentials), (owners[index], action))
                    .await?
                    .0;
        }
    }
    Ok(transaction)
}

/// The permission a person needs to take `action` on a run.
pub(crate) fn run_action(action: crate::run_core::runs::models::RunAction) -> Action {
    match action {
        crate::run_core::runs::models::RunAction::Rerun => Action::RunRerun,
        crate::run_core::runs::models::RunAction::Cancel => Action::RunCancel,
    }
}
