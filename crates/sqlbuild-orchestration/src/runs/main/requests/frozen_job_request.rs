//! Freeze published jobs for manual and sensor requests in their owning transaction.

use std::collections::{BTreeMap, BTreeSet};

use uuid::Uuid;

use crate::declarations::types::JobDefinition;
use crate::runs::_helpers::requests::adhoc::publication_plan;
use crate::runs::_helpers::requests::job_rerun::link_group_rerun;
use crate::runs::_helpers::requests::past_runs::rerun_member_audits;
use crate::runs::_helpers::requests::rerun_bounds::rerun_source;
use crate::runs::constants::FULL_REFRESH_SETTING;
use crate::runs::main::requests::frozen_job_inputs::frozen_job_inputs;
use crate::runs::models::{JobRunRequest, RunCommand, RunNarrowing, RunRequest};
use crate::runs::types::CommandPlanner;
use crate::snapshots::constants::UNREADABLE_WORDING;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::runs::models::{RunKind, RunOrigin};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// Without a planner, a request that narrows the job is refused; a stored job that no longer decodes fails only this request, as `ControlError::UnreadableSnapshot`.
pub(crate) async fn frozen_job_request(
    transaction: ControlTransaction,
    (context, planner): (&AuditContext, Option<&dyn CommandPlanner>),
    request: &JobRunRequest,
) -> Result<(ControlTransaction, RunRequest), ControlError> {
    let (transaction, jobs) = query(
        transaction,
        "SELECT j.snapshot_id, j.definition_json, j.kind, s.image_id FROM {prefix}jobs j \
         JOIN {prefix}current_snapshots c ON c.location_id=j.location_id AND c.target=j.target AND c.snapshot_id=j.snapshot_id \
         JOIN {prefix}snapshots s ON s.snapshot_id=j.snapshot_id WHERE j.location_id=$1 AND j.target=$2 AND j.job_key=$3",
        vec![Parameter::Id(request.location_id), Parameter::Text(request.target.clone()), Parameter::Text(request.job_key.clone())],
    ).await?;
    let row = jobs.first().ok_or_else(|| {
        ControlError::Invalid("published job not found in this location and target".into())
    })?;
    let snapshot_id = serde_json::from_value(row["snapshot_id"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let mut definition: JobDefinition = serde_json::from_value(row["definition_json"].clone())
        .map_err(|error| ControlError::UnreadableSnapshot {
            snapshot_id,
            run_id: None,
            detail: error.to_string(),
            wording: UNREADABLE_WORDING,
        })?;
    let image_id = serde_json::from_value(row["image_id"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    let kind: RunKind = serde_json::from_value(row["kind"].clone())
        .map_err(|error| ControlError::Invalid(error.to_string()))?;
    refuse_build_options(definition.work.command(), request)?;
    if request.full_refresh {
        definition
            .settings
            .insert(FULL_REFRESH_SETTING.into(), serde_json::Value::Bool(true));
    }
    let (transaction, (narrowing, selection, (source, member_audits))) = narrowed(
        transaction,
        (planner, snapshot_id, kind),
        (request, definition.selection),
    )
    .await?;
    definition.selection = selection;
    let (transaction, inputs) =
        frozen_job_inputs(transaction, snapshot_id, (kind, &definition)).await?;
    let frozen = RunRequest {
        run_id: request.run_id,
        location_id: request.location_id,
        target: request.target.clone(),
        snapshot_id,
        image_id,
        kind,
        command: inputs.command,
        origin: if request.window.is_some() {
            RunOrigin::Backfill
        } else {
            RunOrigin::Manual
        },
        job_key: Some(request.job_key.clone()),
        parent_run_id: None,
        root_run_id: request.run_id,
        trigger_id: None,
        tick_id: None,
        rerun_of_run_id: None,
        requested_by: context.actor.clone(),
        priority: request.priority,
        selection: definition.selection,
        write_set: inputs.write_set,
        settings: inputs.settings,
        window: request.window.clone(),
        job_concurrency_limits: definition.job_concurrency_limits,
        narrowing,
        jobs: Default::default(),
        job_settings: Default::default(),
        retry: None,
        member_attempt: None,
        chain_run_id: None,
        stale_reads: Vec::new(),
        adhoc_group: None,
        member_audits,
        load: false,
        inherited_window: false,
        named_sinks: Default::default(),
    };
    link_group_rerun(transaction, source, frozen).await
}

/// Refuses a full refresh, a window or narrowing that the job's command cannot take.
fn refuse_build_options(command: RunCommand, request: &JobRunRequest) -> Result<(), ControlError> {
    if command != RunCommand::Build && (request.full_refresh || request.window.is_some()) {
        return Err(ControlError::Invalid(format!(
            "a {} job has nothing to refresh or backfill; only build jobs take a full refresh or a window",
            command.as_str()
        )));
    }
    if command == RunCommand::Janitor && (!request.select.is_empty() || !request.exclude.is_empty())
    {
        return Err(ControlError::Invalid(
            "a janitor job covers its whole target and cannot be narrowed".into(),
        ));
    }
    Ok(())
}

/// The request's narrowing, and the job's or group's nodes that `sqb build --select … --exclude …` also selects, so graph operators stop at its edge, with the one past run the selectors name, whose nodes it takes but never its settings, and, for a group, the failed singular audits it reruns in the members that ran them; never a node outside it. A request that narrows nothing keeps every node.
async fn narrowed(
    transaction: ControlTransaction,
    (planner, snapshot_id, kind): (Option<&dyn CommandPlanner>, Uuid, RunKind),
    (request, selection): (&JobRunRequest, BTreeSet<String>),
) -> Result<
    (
        ControlTransaction,
        (
            Option<RunNarrowing>,
            BTreeSet<String>,
            (Option<Uuid>, BTreeMap<String, BTreeSet<String>>),
        ),
    ),
    ControlError,
> {
    if request.select.is_empty() && request.exclude.is_empty() {
        return Ok((transaction, (None, selection, (None, BTreeMap::new()))));
    }
    let invalid = |message: &str| Err(ControlError::Invalid(message.into()));
    let Some(planner) = planner else {
        return invalid("this request cannot narrow a job");
    };
    if request
        .select
        .iter()
        .chain(&request.exclude)
        .any(|token| token.trim().is_empty() || token.starts_with('-'))
    {
        return invalid("job selectors must be selector tokens, not flags");
    }
    let mut command: Vec<String> = vec!["build".into()];
    for (flag, tokens) in [
        ("--select", &request.select),
        ("--exclude", &request.exclude),
    ] {
        if !tokens.is_empty() {
            command.push(flag.into());
            command.extend(tokens.iter().cloned());
        }
    }
    command.push("--no-inherit".into());
    let (transaction, plan) = publication_plan(
        transaction,
        (planner, (request.location_id, &request.target), snapshot_id),
        &command,
    )
    .await?;
    let (plan, past) = plan.map_err(ControlError::Invalid)?;
    let narrowed: BTreeSet<String> = selection.intersection(&plan.selection).cloned().collect();
    let (transaction, audits) = if kind == RunKind::JobGroup {
        rerun_member_audits(
            transaction,
            (snapshot_id, &request.job_key),
            (&plan.selection, &past),
        )
        .await?
    } else {
        (transaction, Ok(BTreeMap::new()))
    };
    let audits = audits.map_err(ControlError::Invalid)?;
    if narrowed.is_empty() && audits.is_empty() {
        return invalid(if kind == RunKind::JobGroup {
            "the selectors leave none of the group's nodes"
        } else {
            "the selectors leave none of the job's nodes"
        });
    }
    let narrowing = RunNarrowing {
        select: request.select.clone(),
        exclude: request.exclude.clone(),
    };
    Ok((
        transaction,
        (
            Some(narrowing),
            narrowed,
            (rerun_source(&command, &past), audits),
        ),
    ))
}
