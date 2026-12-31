//! Resolve a command against the current publication and freeze it as an ad-hoc run request.

use crate::runs::_helpers::requests::prepared_calls::plan_off_worker;
use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;
use uuid::Uuid;

use crate::adhoc_groups::main::named_jobs_run::named_jobs_run;
use crate::adhoc_groups::models::FrozenGroup;
use crate::authorization::main::decisions::decide_person_scopes::decide_person_scopes;
use crate::authorization::models::Action;
use crate::authorization::types::PermissionScope;
use crate::runs::_helpers::lifecycle::pinned_jobs::build_settings;
use crate::runs::_helpers::lifecycle::publications::{cached_publication, current_publication};
use crate::runs::_helpers::requests::group_plan::frozen_command;
use crate::runs::_helpers::requests::janitor_bounds::janitor_beyond_project;
use crate::runs::_helpers::requests::job_rerun::keep_source_job;
use crate::runs::_helpers::requests::past_runs::read_past_runs;
use crate::runs::_helpers::requests::permissions::{
    authorize_execution, beyond_rerun_denial, execution_scopes, job_denial,
};
use crate::runs::_helpers::requests::publication::publish_request;
use crate::runs::_helpers::requests::rerun_bounds::{rerun_fit, rerun_source};
use crate::runs::constants::{ADHOC_AUDIT_TAG, ADHOC_GROUP_CODE, LOAD_VERB};
use crate::runs::models::{
    AdhocCheckRequest, AdhocPermission, AdhocRunRequest, CommandPlan, RerunFit, RunCommand,
    RunRequest, RunSoFar,
};
use crate::runs::types::{CommandPlanner, FrozenCommand, PastRuns};
use crate::snapshots::main::write_sets::held_write_set::held_write_set;
use crate::snapshots::main::write_sets::holds_on_nodes::holds_on_nodes;
use crate::snapshots::models::CachedPublication;
use dagnet_auth::credentials::main::audit::append_audit::append_audit;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::access::main::authorize_listing::authorize_listing;
use dagnet_server::api::models::DefaultRole;
use dagnet_server::groups::models::RunStatus;
use dagnet_server::runs::main::history::record_authored::record_authored;
use dagnet_server::runs::main::history::refuse_derived_run_id::refuse_derived_run_id;
use dagnet_server::runs::main::history::request_retry::request_retry;
use dagnet_server::runs::main::lifecycle::replace_queued_retries::replace_queued_retries;
use dagnet_server::runs::models::{RunKind, RunOrigin};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};

/// A frozen ad-hoc request with its verb, how it fits a rerun of the runs it names, and which of those are still under way.
#[derive(Debug)]
pub(crate) struct FrozenAdhoc {
    pub(crate) verb: String,
    pub(crate) request: RunRequest,
    pub(crate) fit: RerunFit,
    pub(crate) still_running: Vec<RunSoFar>,
}

/// The frozen request, its verb, its rerun fit and the named runs still under way, with the jobs it names with no group, or why the command cannot run, such as a build of one job group; `run_id` comes from the caller.
pub(crate) async fn frozen_adhoc_request(
    transaction: ControlTransaction,
    (context, planner): (&AuditContext, &dyn CommandPlanner),
    (request, run_id): (&AdhocCheckRequest, Uuid),
) -> Result<(ControlTransaction, Result<FrozenCommand, String>), ControlError> {
    let (transaction, current) =
        current_publication(transaction, planner, (request.location_id, &request.target)).await?;
    let Some((snapshot, publication)) = current else {
        return Ok((
            transaction,
            Err("this target has no publication yet".into()),
        ));
    };
    let (transaction, frozen) = frozen_command(
        transaction,
        context,
        (snapshot.snapshot_id, &publication),
        (request, run_id),
    )
    .await?;
    let frozen = frozen.and_then(|(frozen, group)| match group {
        Some(FrozenGroup {
            group: Some(group), ..
        }) => Err(group_refusal(&[group])),
        group => Ok((frozen, group)),
    });
    Ok((transaction, frozen))
}

/// Why an ad-hoc run that builds job groups is refused: only a group's own run builds its members, each as its own build.
pub(in crate::runs) fn group_refusal(groups: &[String]) -> String {
    if let [group] = groups {
        return format!(
            "{ADHOC_GROUP_CODE}: job_group:{group} is a job group, which an ad-hoc run would build as one \
             build; run the group instead (its Run, or job_key \"{group}\"), which builds each \
             member as its own build"
        );
    }
    let named: Vec<String> = groups
        .iter()
        .map(|group| format!("job_group:{group}"))
        .collect();
    let keys: Vec<String> = groups.iter().map(|group| format!("\"{group}\"")).collect();
    format!(
        "{ADHOC_GROUP_CODE}: {} are job groups, which an ad-hoc run would build as one build; run \
         each group instead (its Run, or job_key {}), which builds each member as its own build",
        listed(&named),
        listed(&keys)
    )
}

/// `items` as an English list: `a and b`, `a, b and c`.
fn listed(items: &[String]) -> String {
    match items.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    }
}

/// [`frozen_adhoc_request`] over a publication the caller already holds, for any command, a group's included.
pub(crate) async fn frozen_publication_request(
    transaction: ControlTransaction,
    context: &AuditContext,
    (snapshot_id, publication): (Uuid, &CachedPublication),
    (request, run_id): (&AdhocCheckRequest, Uuid),
) -> Result<(ControlTransaction, Result<FrozenAdhoc, String>), ControlError> {
    let ids = publication.prepared.run_selector_ids(&request.command);
    let (transaction, past) =
        read_past_runs(transaction, (request.location_id, &request.target), &ids).await?;
    let past = match past {
        Ok(past) => past,
        Err(refusal) => return Ok((transaction, Err(refusal))),
    };
    let planned = plan_off_worker(&publication.prepared, &request.command, past.clone()).await?;
    let plan = match planned {
        Ok(plan) => plan,
        Err(refusal) => return Ok((transaction, Err(refusal))),
    };
    let command = if plan.verb == LOAD_VERB {
        Some(RunCommand::Build)
    } else {
        RunCommand::of_verb(&plan.verb)
    };
    let Some(command) = command else {
        let refusal = format!("run processes do not run sqb {}", plan.verb);
        return Ok((transaction, Err(refusal)));
    };
    let transaction = if command == RunCommand::Janitor {
        let (transaction, beyond) =
            janitor_beyond_project(transaction, snapshot_id, &plan.settings).await?;
        if let Some(refusal) = beyond {
            return Ok((transaction, Err(refusal)));
        }
        transaction
    } else {
        transaction
    };
    let effective = build_settings((&plan.settings, &plan.job_settings));
    let writers = held_write_set(&publication.writers, (&plan.selection, &effective));
    let (transaction, images) = query(
        transaction,
        "SELECT image_id FROM {prefix}snapshots WHERE snapshot_id=$1",
        vec![Parameter::Id(snapshot_id)],
    )
    .await?;
    let image_id = images
        .first()
        .and_then(|row| row["image_id"].as_str())
        .map(str::to_owned);
    let (transaction, (beyond, running)) = named_runs(transaction, &past).await?;
    let write_set: BTreeSet<String> = match command {
        RunCommand::Janitor => held_write_set(
            &publication.writers,
            (
                &publication.writers.keys().cloned().collect(),
                &BTreeMap::new(),
            ),
        ),
        RunCommand::Clone => writers,
        _ => match plan.verb.as_str() {
            "build" | LOAD_VERB => writers,
            "seed" => writers
                .into_iter()
                .filter(|key| key.starts_with("seed:"))
                .collect(),
            _ => BTreeSet::new(),
        },
    };
    let mut frozen = RunRequest {
        run_id,
        location_id: request.location_id,
        target: request.target.clone(),
        snapshot_id,
        image_id,
        kind: RunKind::Adhoc,
        command,
        origin: RunOrigin::Manual,
        job_key: None,
        parent_run_id: None,
        root_run_id: run_id,
        trigger_id: None,
        tick_id: None,
        rerun_of_run_id: None,
        requested_by: context.actor.clone(),
        priority: request.priority,
        selection: plan.selection,
        write_set,
        settings: plan.settings,
        window: None,
        job_concurrency_limits: BTreeMap::new(),
        narrowing: None,
        jobs: plan.jobs,
        job_settings: plan.job_settings,
        retry: None,
        member_attempt: None,
        chain_run_id: None,
        stale_reads: Vec::new(),
        adhoc_group: None,
        member_audits: Default::default(),
        load: plan.verb == LOAD_VERB,
        inherited_window: plan.inherited_window,
        named_sinks: plan.named_sinks,
    };
    let fit = rerun_fit(&request.command, (&frozen, &past), &beyond);
    if fit == RerunFit::Within {
        frozen.origin = RunOrigin::Rerun;
    }
    let mut transaction = transaction;
    if fit == RerunFit::Within
        && let Some(source) = rerun_source(&request.command, &past)
    {
        let kept;
        (transaction, kept) = keep_source_job(transaction, source, frozen.clone()).await?;
        if let Some(job_run) = kept {
            let effective = build_settings((&job_run.settings, &job_run.job_settings));
            frozen = RunRequest {
                write_set: held_write_set(&publication.writers, (&job_run.selection, &effective)),
                ..job_run
            };
        }
    }
    let still_running: Vec<RunSoFar> = past
        .iter()
        .filter(|(_, run)| running.contains(&run.run_id))
        .map(|(written, run)| RunSoFar {
            run: written.clone(),
            failed: run.failed.len(),
            skipped: run.skipped.len(),
        })
        .collect();
    Ok((
        transaction,
        Ok(FrozenAdhoc {
            verb: plan.verb,
            request: frozen,
            fit,
            still_running,
        }),
    ))
}

/// Of the `past` runs, why rerunning each one needs run.adhoc (an ad-hoc run, a person's build of named jobs or one of its members included, whose rerun launched within the runs it named reran no ad-hoc work, or a clone or janitor run, which a build doesn't repeat), and those still under way.
async fn named_runs(
    transaction: ControlTransaction,
    past: &PastRuns,
) -> Result<
    (
        ControlTransaction,
        (BTreeMap<Uuid, &'static str>, BTreeSet<Uuid>),
    ),
    ControlError,
> {
    if past.is_empty() {
        return Ok((transaction, Default::default()));
    }
    let ids: BTreeSet<Uuid> = past.values().map(|run| run.run_id).collect();
    let places: Vec<String> = (1..=ids.len()).map(|n| format!("${n}")).collect();
    let (transaction, rows) = query(
        transaction,
        &format!(
            "SELECT run_id, kind, origin, rerun_of_run_id, status, request_json FROM {{prefix}}runs WHERE run_id IN ({})",
            places.join(",")
        ),
        ids.into_iter().map(Parameter::Id).collect(),
    )
    .await?;
    let (mut beyond, mut running) = (BTreeMap::new(), BTreeSet::new());
    for row in &rows {
        let Some(id) = row["run_id"].as_str() else {
            continue;
        };
        let run_id = Uuid::parse_str(id)
            .map_err(|error| ControlError::Schema(format!("stored run ID: {error}")))?;
        let launched_rerun =
            row["origin"].as_str() == Some("rerun") && row["rerun_of_run_id"].is_null();
        let command: RunCommand = serde_json::from_value(
            row["request_json"]
                .get("command")
                .cloned()
                .unwrap_or_else(|| json!(RunCommand::Build)),
        )
        .map_err(|error| ControlError::Schema(format!("stored run command: {error}")))?;
        let stored: &serde_json::Value = &row["request_json"];
        let pins_jobs: bool = row["kind"].as_str() == Some("job")
            && stored["jobs"]
                .as_object()
                .is_some_and(|jobs| !jobs.is_empty());
        let person_build: bool =
            row["kind"].as_str() == Some("adhoc") || pins_jobs || !stored["adhoc_group"].is_null();
        if person_build && !launched_rerun {
            beyond.insert(run_id, "an ad-hoc run");
        } else if command == RunCommand::Clone {
            beyond.insert(run_id, "a clone run");
        } else if command == RunCommand::Janitor {
            beyond.insert(run_id, "a janitor run");
        }
        let status: RunStatus = serde_json::from_value(row["status"].clone())
            .map_err(|error| ControlError::Schema(format!("stored run status: {error}")))?;
        if !status.is_terminal() {
            running.insert(run_id);
        }
    }
    Ok((transaction, (beyond, running)))
}

/// `command` planned over one publication's nodes and its jobs, with the past runs its selectors name, or why the planner refuses it.
pub(crate) async fn publication_plan(
    transaction: ControlTransaction,
    (planner, scope, snapshot_id): (&dyn CommandPlanner, (Uuid, &str), Uuid),
    command: &[String],
) -> Result<(ControlTransaction, Result<(CommandPlan, PastRuns), String>), ControlError> {
    let (transaction, publication) =
        cached_publication(transaction, planner, (scope, snapshot_id)).await?;
    let ids = publication.prepared.run_selector_ids(command);
    let (transaction, past) = read_past_runs(transaction, scope, &ids).await?;
    let planned = match past {
        Ok(past) => plan_off_worker(&publication.prepared, command, past.clone())
            .await?
            .map(|plan| (plan, past)),
        Err(refusal) => Err(refusal),
    };
    Ok((transaction, planned))
}

/// The action launching an ad-hoc build needs: run.adhoc, or for a rerun within the runs it names run.rerun, or run.adhoc when the person holds only that.
async fn launch_action(
    transaction: ControlTransaction,
    principal_id: Uuid,
    (frozen, fit): (&RunRequest, &RerunFit),
) -> Result<(ControlTransaction, Action), ControlError> {
    if *fit != RerunFit::Within {
        return Ok((transaction, Action::RunAdhoc));
    }
    let mut scopes: Vec<PermissionScope> = Vec::new();
    for action in [Action::RunRerun, Action::RunAdhoc] {
        let first = execution_scopes(frozen, std::slice::from_ref(frozen), action)
            .into_iter()
            .next();
        scopes.extend(first.map(|(scope, _)| scope));
    }
    let (transaction, refusals) =
        decide_person_scopes(transaction, principal_id, (&frozen.target, &scopes)).await?;
    let adhoc_only = refusals.is_some_and(|refused| matches!(refused.as_slice(), [Some(_), None]));
    let action = if adhoc_only {
        Action::RunAdhoc
    } else {
        Action::RunRerun
    };
    Ok((transaction, action))
}

/// A refusal as a person sees it: of run.adhoc for a build that names runs, saying how it goes beyond them.
fn beyond_reason(action: Action, fit: &RerunFit, reason: String) -> String {
    match fit {
        RerunFit::Beyond(beyond) if action == Action::RunAdhoc => {
            beyond_rerun_denial(&reason, beyond)
        }
        _ => reason,
    }
}

/// Every permission launching `frozen` needs, decided as the launch would but without recording a denial.
pub(in crate::runs) async fn permission_decisions(
    transaction: ControlTransaction,
    principal_id: Uuid,
    (frozen, fit): (&RunRequest, &RerunFit),
) -> Result<(ControlTransaction, Vec<AdhocPermission>), ControlError> {
    let (transaction, action) = launch_action(transaction, principal_id, (frozen, fit)).await?;
    let (scopes, jobs): (Vec<PermissionScope>, Vec<Option<String>>) =
        execution_scopes(frozen, std::slice::from_ref(frozen), action)
            .into_iter()
            .unzip();
    let (transaction, refusals) =
        decide_person_scopes(transaction, principal_id, (&frozen.target, &scopes)).await?;
    let inactive = Some("authenticated active person required".to_owned());
    let refusals: Vec<Option<String>> = refusals.unwrap_or_else(|| vec![inactive; scopes.len()]);
    let mut permissions: Vec<AdhocPermission> = Vec::with_capacity(scopes.len());
    for (scope, (reason, job)) in scopes.iter().zip(refusals.into_iter().zip(jobs)) {
        let allowed = reason.is_none();
        let reason = shown_reason(reason, job).map(|shown| beyond_reason(scope.action, fit, shown));
        permissions.push(AdhocPermission {
            action: scope.action,
            allowed,
            reason,
        });
    }
    Ok((transaction, permissions))
}

/// A refusal as a person sees it, naming the pinned job whose settings need the permission.
fn shown_reason(reason: Option<String>, job: Option<String>) -> Option<String> {
    let reason: String = reason?;
    Some(match job {
        Some(job) => job_denial(&job, &reason),
        None => reason,
    })
}

/// Resolve, authorise on the exact resolved nodes, publish and audit; workers never re-resolve the caller's selectors.
pub(in crate::runs) async fn request_adhoc_run_in(
    transaction: ControlTransaction,
    (context, principal_id): (&AuditContext, Uuid),
    (planner, request): (&dyn CommandPlanner, &AdhocRunRequest),
) -> Result<(ControlTransaction, bool), ControlError> {
    refuse_derived_run_id(request.run_id)?;
    let (transaction, context) = authorize_listing::<crate::authorization::models::Action>(
        transaction,
        (context, principal_id),
        (request.location_id, &request.target),
        DefaultRole::None,
    )
    .await?;
    if request.reason.trim().is_empty() || request.command.is_empty() {
        return Err(ControlError::Invalid(
            "an ad-hoc run needs a command and a reason".into(),
        ));
    }
    let authored = json!(request);
    let (transaction, retry) =
        request_retry(transaction, &context, (request.run_id, &authored)).await?;
    if retry {
        return Ok((transaction, false));
    }
    let check = AdhocCheckRequest {
        location_id: request.location_id,
        target: request.target.clone(),
        command: request.command.clone(),
        priority: request.priority,
    };
    let (transaction, frozen) =
        frozen_adhoc_request(transaction, (&context, planner), (&check, request.run_id)).await?;
    let (
        FrozenAdhoc {
            verb,
            request: frozen,
            fit,
            ..
        },
        group,
    ) = frozen.map_err(ControlError::Invalid)?;
    let (transaction, decided) =
        permission_decisions(transaction, principal_id, (&frozen, &fit)).await?;
    let Some(launching) = decided.first() else {
        return Err(ControlError::Schema(
            "a launch decides at least its own action".into(),
        ));
    };
    let (action, refused) = (launching.action, !launching.allowed);
    let (mut transaction, mut context) =
        authorize_execution(transaction, (&context, principal_id), (&frozen, action))
            .await
            .map_err(|error| match error {
                ControlError::Denied {
                    reason,
                    decision_id,
                } if refused => ControlError::Denied {
                    reason: beyond_reason(action, &fit, reason),
                    decision_id,
                },
                error => error,
            })?;
    for member in named_members(group.as_ref()) {
        (transaction, context) =
            authorize_execution(transaction, (&context, principal_id), (member, action)).await?;
    }
    let (transaction, frozen) = match group {
        Some(FrozenGroup { named, members, .. }) if !named.is_empty() => {
            named_jobs_run(transaction, (&frozen, &named, &members)).await?
        }
        _ => (transaction, frozen),
    };
    let (transaction, _) = publish_request(transaction, &frozen).await?;
    let transaction = if frozen.chain_run_id.is_some() {
        replace_queued_retries::<crate::runs::models::SqlRunHost>(transaction, &frozen).await?
    } else {
        transaction
    };
    let transaction = record_authored(transaction, &context, (request.run_id, &authored)).await?;
    let transaction = append_audit(
        transaction,
        &context,
        (Uuid::new_v5(&request.run_id, ADHOC_AUDIT_TAG), "run.adhoc_requested"),
        (
            json!({"location_id": request.location_id, "target": request.target, "run_id": request.run_id}),
            json!(null),
            json!({"request": request, "verb": verb, "frozen": frozen}),
        ),
    )
    .await?;
    Ok((transaction, true))
}

/// The frozen builds of the jobs a build naming jobs with no group runs, each authorized as its own build, since its job's build-wide settings apply to it alone; none for any other build.
pub(in crate::runs) fn named_members(group: Option<&FrozenGroup>) -> Vec<&RunRequest> {
    match group {
        Some(FrozenGroup { named, members, .. }) if !named.is_empty() => {
            members.iter().map(|(_, member)| member).collect()
        }
        _ => Vec::new(),
    }
}

/// Whether the person holds view on every one of `nodes`, the target's current nodes, decided without recording a denial; the nodes come back for the dry run's later checks.
pub(crate) async fn viewed_nodes(
    transaction: ControlTransaction,
    principal_id: Uuid,
    (location_id, target): (Uuid, &str),
    nodes: BTreeSet<String>,
) -> Result<(ControlTransaction, bool, BTreeSet<String>), ControlError> {
    let (transaction, viewing) = holds_on_nodes(
        transaction,
        principal_id,
        (Action::View, location_id, target),
        nodes.clone(),
    )
    .await?;
    Ok((transaction, viewing, nodes))
}
