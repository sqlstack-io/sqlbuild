//! A plan or dry run of a group freezes each member as the group's run builds it, so neither ever merges the members' settings.

use std::collections::{BTreeMap, BTreeSet};

use uuid::Uuid;

use crate::adhoc_groups::models::FrozenGroup;
use crate::declarations::main::definitions::frozen_definitions::frozen_definitions;
use crate::platform::models::PlanMember;
use crate::run_core::runs::models::RunKind;
use crate::runs::_helpers::lifecycle::pinned_jobs::build_settings;
use crate::runs::_helpers::lifecycle::publications::current_publication;
use crate::runs::_helpers::requests::adhoc::FrozenAdhoc;
use crate::runs::_helpers::requests::adhoc::{frozen_publication_request, group_refusal};
use crate::runs::_helpers::requests::past_runs::read_past_runs;
use crate::runs::_helpers::requests::prepared_calls::off_worker;
use crate::runs::constants::PLAN_REASON;
use crate::runs::main::requests::frozen_job_request::frozen_job_request;
use crate::runs::models::{AdhocCheckRequest, JobRunRequest, RerunFit, RunRequest};
use crate::runs::models::{PlanJob, PlanRequest};
use crate::runs::types::{CommandPlanner, FrozenCommand, JobGroupBuild};
use crate::snapshots::main::write_sets::held_write_set::held_write_set;
use crate::snapshots::models::CachedPublication;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// A frozen plan request and its verb; for a group, its members one by one, the request holding all their nodes, writers and jobs.
#[derive(Debug)]
pub(crate) struct FrozenPlan {
    pub(crate) verb: String,
    pub(crate) request: RunRequest,
    pub(crate) members: Vec<crate::platform::models::PlanMember>,
}

/// The frozen command, or why it cannot run; for a build naming one group, or jobs with no group, its members frozen one by one and joined into one request, with each member's own request.
pub(in crate::runs) async fn frozen_command(
    mut transaction: ControlTransaction,
    context: &AuditContext,
    (snapshot_id, publication): (Uuid, &CachedPublication),
    (request, run_id): (&AdhocCheckRequest, Uuid),
) -> Result<(ControlTransaction, Result<FrozenCommand, String>), ControlError> {
    let ids = publication.prepared.run_selector_ids(&request.command);
    let past;
    (transaction, past) =
        read_past_runs(transaction, (request.location_id, &request.target), &ids).await?;
    let past = match past {
        Ok(past) => past,
        Err(refusal) => return Ok((transaction, Err(refusal))),
    };
    let command = request.command.clone();
    let grouped = off_worker(&publication.prepared, move |prepared| {
        prepared.grouped_build(&command, &past)
    })
    .await?;
    let (group, commands, named) = match grouped {
        Err(refusal) => return Ok((transaction, Err(refusal))),
        Ok(None) => {
            let (transaction, frozen) = frozen_publication_request(
                transaction,
                context,
                (snapshot_id, publication),
                (request, run_id),
            )
            .await?;
            return Ok((transaction, frozen.map(|frozen| (frozen, None))));
        }
        Ok(Some(JobGroupBuild::Merged(groups))) => {
            return Ok((transaction, Err(group_refusal(&groups))));
        }
        Ok(Some(JobGroupBuild::Members(group, commands))) => (Some(group), commands, Vec::new()),
        Ok(Some(JobGroupBuild::Jobs(named))) => {
            let commands: Vec<(String, Vec<String>)> = named
                .iter()
                .map(|job| (job.job.clone(), job.command.clone()))
                .collect();
            (None, commands, named)
        }
    };
    let mut together: Option<FrozenAdhoc> = None;
    let mut members: Vec<(String, RunRequest)> = Vec::new();
    for (job, command) in commands {
        let member_request = AdhocCheckRequest {
            command,
            ..request.clone()
        };
        let frozen;
        (transaction, frozen) = frozen_publication_request(
            transaction,
            context,
            (snapshot_id, publication),
            (&member_request, run_id),
        )
        .await?;
        let mut member: FrozenAdhoc = match frozen {
            Ok(member) => member,
            Err(refusal) => return Ok((transaction, Err(format!("{job}: {refusal}")))),
        };
        if let Some(named) = named.iter().find(|named| named.job == job) {
            member.request = left_to(publication, member.request, &named.selection);
        }
        members.push((job, member.request.clone()));
        together = Some(joined(together, member));
    }
    let Some(together) = together else {
        return Ok((
            transaction,
            Err(format!(
                "no member of {} selects a node",
                group.as_deref().unwrap_or("the named jobs")
            )),
        ));
    };
    let group = FrozenGroup {
        group,
        members,
        named,
    };
    Ok((transaction, Ok((together, Some(group)))))
}

/// `member`, a named job's frozen request, building only `selection`, the nodes left to it once earlier members took theirs.
fn left_to(
    publication: &CachedPublication,
    mut member: RunRequest,
    selection: &BTreeSet<String>,
) -> RunRequest {
    if member.selection == *selection {
        return member;
    }
    member.selection = member.selection.intersection(selection).cloned().collect();
    member
        .named_sinks
        .retain(|sink| member.selection.contains(sink));
    for pinned in member.jobs.values_mut() {
        pinned.selection = pinned.selection.intersection(selection).cloned().collect();
    }
    let effective = build_settings((&member.settings, &member.job_settings));
    member.write_set = held_write_set(&publication.writers, (&member.selection, &effective));
    member
}

/// `member` added to the members frozen so far: their nodes, writers, jobs and runs still under way together, a rerun only when every member is one.
fn joined(together: Option<FrozenAdhoc>, member: FrozenAdhoc) -> FrozenAdhoc {
    let Some(mut all) = together else {
        return member;
    };
    all.request.selection.extend(member.request.selection);
    all.request.write_set.extend(member.request.write_set);
    all.request.jobs.extend(member.request.jobs);
    all.request.named_sinks.extend(member.request.named_sinks);
    all.fit = match (all.fit, member.fit) {
        (RerunFit::Beyond(how), _) | (_, RerunFit::Beyond(how)) => RerunFit::Beyond(how),
        (RerunFit::Within, RerunFit::Within) => RerunFit::Within,
        _ => RerunFit::NotRerun,
    };
    for run in member.still_running {
        if !all.still_running.contains(&run) {
            all.still_running.push(run);
        }
    }
    all
}

/// The frozen command; for a command naming one group or several jobs, its members in the order they run, each with the nodes the members it waits for build before it; a command naming one job plans as one build.
pub(in crate::runs) async fn frozen_plan(
    transaction: ControlTransaction,
    (context, planner): (&AuditContext, &dyn CommandPlanner),
    (location_id, target, request): (Uuid, &str, &PlanRequest),
) -> Result<(ControlTransaction, FrozenPlan), ControlError> {
    if let Some(job) = &request.job {
        return frozen_job_plan(
            transaction,
            (context, planner),
            (location_id, target, request),
            job,
        )
        .await;
    }
    let (transaction, current) =
        current_publication(transaction, planner, (location_id, target)).await?;
    let (snapshot, publication) = current
        .ok_or_else(|| ControlError::Invalid("this target has no publication yet".into()))?;
    let snapshot_id = snapshot.snapshot_id;
    let check = AdhocCheckRequest {
        location_id,
        target: target.to_owned(),
        command: request.command.clone(),
        priority: 0,
    };
    let (transaction, frozen) = frozen_command(
        transaction,
        context,
        (snapshot_id, &publication),
        (&check, request.request_id),
    )
    .await?;
    let (FrozenAdhoc { verb, request, .. }, group) = frozen.map_err(ControlError::Invalid)?;
    let Some(FrozenGroup {
        group,
        members: frozen_members,
        named,
    }) = group.filter(|group| group.group.is_some() || group.members.len() > 1)
    else {
        let plan = FrozenPlan {
            verb,
            request,
            members: Vec::new(),
        };
        return Ok((transaction, plan));
    };
    let (transaction, declaration) = match group {
        Some(group) => {
            let (transaction, mut definitions) =
                frozen_definitions(transaction, [snapshot_id]).await?;
            let declaration = definitions.take(snapshot_id)?.groups.remove(&group);
            (transaction, declaration)
        }
        None => (transaction, None),
    };
    let waits: BTreeMap<String, BTreeSet<String>> = match &declaration {
        Some(declaration) => declaration.jobs.clone(),
        None => named
            .into_iter()
            .map(|named| (named.job, named.waits))
            .collect(),
    };
    let stages: BTreeMap<String, u32> = member_stages(&waits);
    let selections: BTreeMap<&str, &BTreeSet<String>> = frozen_members
        .iter()
        .map(|(job, member)| (job.as_str(), &member.selection))
        .collect();
    let mut members: Vec<PlanMember> = frozen_members
        .iter()
        .map(|(job, member)| PlanMember {
            job: job.clone(),
            stage: stages.get(job).copied().unwrap_or_default(),
            selection: member.selection.clone(),
            jobs: member.jobs.clone(),
            upstream: built_before(&waits, &selections, (job, &member.selection)),
            waits_for: waits.get(job).cloned().unwrap_or_default(),
            not_waited_for: declaration
                .as_ref()
                .and_then(|declaration| declaration.not_waited_for.get(job).cloned())
                .unwrap_or_default(),
            reasons: declaration
                .as_ref()
                .and_then(|declaration| declaration.wait_reasons.get(job).cloned())
                .unwrap_or_default(),
            not_before: declaration
                .as_ref()
                .and_then(|declaration| declaration.not_before.get(job).cloned()),
            start_by: declaration
                .as_ref()
                .and_then(|declaration| declaration.start_by.get(job).cloned()),
        })
        .collect();
    members.sort_by(|left, right| (left.stage, &left.job).cmp(&(right.stage, &right.job)));
    Ok((
        transaction,
        FrozenPlan {
            verb,
            request,
            members,
        },
    ))
}

/// A job's run frozen exactly as launching it freezes it, so its plan previews what Run starts; a group is planned from its command, member by member.
async fn frozen_job_plan(
    transaction: ControlTransaction,
    (context, planner): (&AuditContext, &dyn CommandPlanner),
    (location_id, target, request): (Uuid, &str, &PlanRequest),
    job: &PlanJob,
) -> Result<(ControlTransaction, FrozenPlan), ControlError> {
    if !request.command.is_empty() {
        return Err(ControlError::Invalid(
            "a plan names a command or a job, not both".into(),
        ));
    }
    let launch = JobRunRequest {
        run_id: request.request_id,
        location_id,
        target: target.to_owned(),
        job_key: job.job_key.clone(),
        reason: PLAN_REASON.into(),
        priority: 0,
        window: None,
        full_refresh: false,
        select: job.select.clone(),
        exclude: job.exclude.clone(),
    };
    let (transaction, frozen) =
        frozen_job_request(transaction, (context, Some(planner)), &launch).await?;
    if frozen.kind == RunKind::JobGroup {
        return Err(ControlError::Invalid(format!(
            "{} is a job group; plan it with `sqb build --select job_group:{}`, which plans each member as the group's run builds it",
            job.job_key, job.job_key
        )));
    }
    Ok((
        transaction,
        FrozenPlan {
            verb: frozen.command.as_str().to_owned(),
            request: frozen,
            members: Vec::new(),
        },
    ))
}

/// The nodes the members `job` waits for build, less its own `selection`: what its plan may count as built.
fn built_before(
    waits: &BTreeMap<String, BTreeSet<String>>,
    selections: &BTreeMap<&str, &BTreeSet<String>>,
    (job, selection): (&str, &BTreeSet<String>),
) -> BTreeSet<String> {
    let mut built: BTreeSet<String> = BTreeSet::new();
    for upstream in waited_for(waits, job) {
        if let Some(upstream) = selections.get(upstream.as_str()) {
            built.extend(upstream.difference(selection).cloned());
        }
    }
    built
}

/// Every member `member` waits for, directly or through the members those wait for.
fn waited_for(waits: &BTreeMap<String, BTreeSet<String>>, member: &str) -> BTreeSet<String> {
    let mut found: BTreeSet<String> = BTreeSet::new();
    let mut pending: Vec<&str> = vec![member];
    while let Some(next) = pending.pop() {
        for upstream in waits.get(next).into_iter().flatten() {
            if found.insert(upstream.clone()) {
                pending.push(upstream);
            }
        }
    }
    found.remove(member);
    found
}

/// Each member's stage: 0 when it waits for no other member, else one more than the latest stage it waits for.
fn member_stages(waits: &BTreeMap<String, BTreeSet<String>>) -> BTreeMap<String, u32> {
    let mut stages: BTreeMap<String, u32> = BTreeMap::new();
    loop {
        let known = stages.len();
        for (member, upstream) in waits {
            if stages.contains_key(member) {
                continue;
            }
            let upstream: Option<Vec<u32>> = upstream
                .iter()
                .map(|name| stages.get(name).copied())
                .collect();
            if let Some(upstream) = upstream {
                let stage = upstream.into_iter().max().map_or(0, |stage| stage + 1);
                stages.insert(member.clone(), stage);
            }
        }
        if stages.len() == known {
            return stages;
        }
    }
}
