//! A job group's plan: every member planned in turn by one runtime call from one read of the synced copy.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;

use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use sqlbuild_orchestration::platform::constants::{
    GROUP_PLAN_REQUEST, PLAN_MEMBER_DIFF_SEPARATOR, PLAN_MEMBERS_KEY,
};
use sqlbuild_orchestration::platform::models::{LocationWorkClient, PlanMember, WorkProgressPings};
use sqlbuild_orchestration::runs::models::RunCommand;
use sqlbuild_orchestration::store::errors::ControlError;
use sqlbuild_orchestration::warehouse_metadata::models::PreviewCopyRead;
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::native_commands::_helpers::location::execution::{plan_failure, without_diffs};
use crate::native_commands::_helpers::location::held_copy::{HELD_COPY, held_copy, hold_copy};
use crate::native_commands::_helpers::location::plan_document::bounded_plan;
use crate::native_commands::_helpers::location::plan_request::{
    given_and_changes, plan_arguments, run_group_plan, selected_names,
};
use crate::native_commands::_helpers::location::plan_reuse::{PLAN_REUSE, reused_plan};
use crate::native_commands::constants::{PLAN_NOT_PRODUCED, PLANNING_STEP};
use crate::native_commands::models::{
    HeldCopy, LocationRuntimeRequest, LocationServe, MemberInput, PlanKey, PlanToKeep,
};
use crate::native_commands::types::{LocationPlan, LocationPlanDiffs, MemberRequests};
use crate::native_commands::types::{PlanSelection, PlanSettings};

/// A group's plan: each member planned in turn by one runtime call from one read of the synced copy, which does the work that is the same for every member once; never kept.
pub(crate) async fn plan_group(
    (options, runtime): (&LocationServe, &mpsc::Sender<LocationRuntimeRequest>),
    (members, settings, fresh): (&[PlanMember], PlanSettings<'_>, bool),
    ((client, session_id, generation), pings): (
        (&LocationWorkClient, Uuid, i64),
        Option<&WorkProgressPings>,
    ),
    stopped: impl Future<Output = Result<(), ControlError>>,
) -> Result<Option<(LocationPlan, Option<PlanToKeep>)>, ControlError> {
    let inputs: Vec<Result<MemberInput, String>> = members
        .iter()
        .map(|member| {
            member_input(
                options,
                (&member.selection, &member.jobs),
                settings,
                RunCommand::Build,
            )
        })
        .collect();
    let mut plans: Vec<Option<LocationPlan>> = Vec::with_capacity(members.len());
    for input in &inputs {
        plans.push(match input {
            Ok(_) => None,
            Err(message) => Some(without_diffs(plan_failure(message))),
        });
    }
    let consumption: bool = inputs
        .iter()
        .any(|input| input.as_ref().is_ok_and(|input| input.consumption));
    let held: HeldCopy =
        match read_copy(options, (client, session_id, generation), consumption).await? {
            Ok(held) => held,
            Err(message) => return Ok(Some((group_plan(members, plans, &message), None))),
        };
    let (reused, requests): MemberRequests =
        member_requests((members, &inputs), (generation, &held, fresh));
    for (index, plan) in reused {
        plans[index] = Some(plan);
    }
    if !requests.is_empty() {
        let request = json!({GROUP_PLAN_REQUEST: {
            "copy": held.path.to_string_lossy(),
            "version": held.version,
            "consumption": held.consumption,
            "project_dir": options.project_dir,
            "target": options.target,
            "stop_marker": pings.map(|pings| &pings.stop_marker),
            "members": requests.iter().map(|(_, request)| request).collect::<Vec<_>>(),
        }});
        if let Some(pings) = pings {
            pings.set_step(PLANNING_STEP);
        }
        let member: RefCell<String> = RefCell::new(PLANNING_STEP.to_owned());
        let on_progress = |reported: &Value| {
            let (current, step): (String, String) = group_step(member.take(), reported);
            member.replace(current);
            if let Some(pings) = pings {
                pings.set_step(&step);
            }
        };
        let Some(planned) =
            run_group_plan(runtime, request, (requests.len(), on_progress), stopped).await?
        else {
            return Ok(None);
        };
        for ((index, _), plan) in requests.iter().zip(planned) {
            plans[*index] = Some(plan);
        }
    }
    Ok(Some((group_plan(members, plans, PLAN_NOT_PRODUCED), None)))
}

/// The members whose plan of this copy can be reused, with their plans, and each other member as its runtime request, both by place in the group.
fn member_requests(
    (members, inputs): (&[PlanMember], &[Result<MemberInput, String>]),
    (generation, held, fresh): (i64, &HeldCopy, bool),
) -> MemberRequests {
    let planned_at: DateTime<Utc> = Utc::now();
    let mut reused_plans: Vec<(usize, LocationPlan)> = Vec::new();
    let mut requests: Vec<(usize, Value)> = Vec::new();
    for (index, (member, input)) in members.iter().zip(inputs).enumerate() {
        let Ok(input) = input else { continue };
        let key: PlanKey = PlanKey {
            argv: input.argv.clone(),
            select: input.select.clone(),
            consumption: held.consumption,
            jobs: member.jobs.clone(),
            given: input.given.clone(),
            upstream: member.upstream.clone(),
        };
        if !fresh
            && let Some(reused) =
                reused_plan(&PLAN_REUSE, (generation, &held.version), &key, planned_at)
        {
            reused_plans.push((index, reused));
            continue;
        }
        requests.push((
            index,
            json!({
                "job": member.job,
                "argv": input.argv,
                "select": input.select,
                "jobs": member.jobs,
                "given": input.given,
                "upstream": member.upstream,
            }),
        ));
    }
    (reused_plans, requests)
}

/// The group's plan document from each member's plan in the group's order, a member left unplanned failing with `missing`; its diffs are stored under each member's name.
fn group_plan(
    members: &[PlanMember],
    plans: Vec<Option<LocationPlan>>,
    missing: &str,
) -> LocationPlan {
    let mut planned: Vec<Value> = Vec::with_capacity(members.len());
    let mut diffs: LocationPlanDiffs = BTreeMap::new();
    for (member, plan) in members.iter().zip(plans) {
        let (document, member_diffs) = plan.unwrap_or_else(|| without_diffs(plan_failure(missing)));
        for (model, diff) in member_diffs {
            diffs.insert(
                format!("{}{PLAN_MEMBER_DIFF_SEPARATOR}{model}", member.job),
                diff,
            );
        }
        planned.push(json!({"job": member.job, "stage": member.stage, "document": document}));
    }
    bounded_plan((json!({PLAN_MEMBERS_KEY: planned}), diffs))
}

/// The member being planned after one runtime line, and the progress step the group plan reports for it: a member the line starts replaces `member`, "Planning member 3 of 62: orders_job", and each step of that member follows it after ` · `.
pub(crate) fn group_step(member: String, reported: &Value) -> (String, String) {
    match reported["step"].as_str() {
        Some(step) => {
            let shown: String = format!("{member} · {step}");
            (member, shown)
        }
        None => {
            let started: String = format!(
                "Planning member {} of {}: {}",
                reported["member"],
                reported["of"],
                reported["job"].as_str().unwrap_or_default()
            );
            (started.clone(), started)
        }
    }
}

/// What one build of `selection` plans with, or why its request is invalid.
pub(crate) fn member_input(
    options: &LocationServe,
    (selection, jobs): PlanSelection<'_>,
    (settings, given): PlanSettings<'_>,
    previews: RunCommand,
) -> Result<MemberInput, String> {
    let argv: Vec<String> = plan_arguments(options, (settings, previews))?;
    let select: Vec<String> = selected_names(selection, jobs)?;
    let (given, consumption): (BTreeSet<String>, bool) = given_and_changes((settings, given), jobs);
    Ok(MemberInput {
        argv,
        select,
        given,
        consumption,
    })
}

/// The synced warehouse copy held for this generation, read again unless unchanged, or why it is unavailable.
pub(crate) async fn read_copy(
    options: &LocationServe,
    (client, session_id, generation): (&LocationWorkClient, Uuid, i64),
    consumption: bool,
) -> Result<Result<HeldCopy, String>, ControlError> {
    let held: Option<HeldCopy> = held_copy(&HELD_COPY, (&options.target, generation), consumption);
    let read_consumption: bool = consumption || held.as_ref().is_some_and(|held| held.consumption);
    let read = PreviewCopyRead {
        session_id,
        generation,
        consumption: read_consumption,
        known_version: held.as_ref().map(|held| held.version.clone()),
        migrations: true,
    };
    let copy = match client.preview_copy(&options.target, &read).await {
        Ok(copy) => copy,
        Err(error) => {
            return Ok(Err(format!(
                "the synced warehouse copy is unavailable: {error}"
            )));
        }
    };
    Ok(Ok(match held {
        Some(held) if copy.unchanged => held,
        _ => hold_copy(&HELD_COPY, options, generation, (copy, read_consumption))?,
    }))
}
