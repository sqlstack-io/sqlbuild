//! A job group's plan from one read of the synced copy: its members dealt across the location's idle plan runtimes, each runtime planning its share in turn in one call.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::future::Future;
use std::sync::PoisonError;
use std::sync::atomic::Ordering;

use chrono::{DateTime, Utc};
use futures_util::stream::{FuturesUnordered, StreamExt};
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

use crate::argv::models::Stream;
use crate::native_commands::_helpers::command::terminal::write_output;
use crate::native_commands::_helpers::location::execution::{plan_failure, without_diffs};
use crate::native_commands::_helpers::location::held_copy::{
    HELD_COPY, held_copy, hold_copy, pin_held,
};
use crate::native_commands::_helpers::location::plan_document::bounded_plan;
use crate::native_commands::_helpers::location::plan_request::{
    given_and_changes, plan_arguments, run_group_plan, selected_names,
};
use crate::native_commands::_helpers::location::plan_reuse::{PLAN_REUSE, reused_plan};
use crate::native_commands::_helpers::location::plan_runtimes::{PLAN_RUNTIMES, borrow_idle};
use crate::native_commands::_helpers::location::published_sets::{PUBLISHED_SETS, published_sets};
use crate::native_commands::constants::{PLAN_NOT_PRODUCED, PLANNING_STEP};
use crate::native_commands::models::{
    HeldCopy, LentRuntimes, LocationRuntimeRequest, LocationServe, MemberInput, PinnedCopy,
    PlanKey, PlanRuntimes, PlanToKeep,
};
use crate::native_commands::types::{
    LocationPlan, LocationPlanDiffs, MemberRequests, SharePlanner,
};
use crate::native_commands::types::{PlanSelection, PlanSettings};

/// A group's plan from one read of the synced copy, its members planned across `runtime` and the location's idle plan runtimes as [`plan_members`] deals them; never kept.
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
    let held: PinnedCopy =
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
        let shared = json!({
            "copy": held.path.to_string_lossy(),
            "version": held.version,
            "consumption": held.consumption,
            "generation": generation,
            "discovered": published_sets(&PUBLISHED_SETS, generation).as_deref(),
            "project_dir": options.project_dir,
            "target": options.target,
            "stop_marker": pings.map(|pings| &pings.stop_marker),
        });
        if let Some(pings) = pings {
            pings.set_step(PLANNING_STEP);
        }
        let on_step = |step: &str| {
            if let Some(pings) = pings {
                pings.set_step(step);
            }
        };
        let members: Vec<Value> = requests
            .iter()
            .map(|(_, request)| request.clone())
            .collect();
        let Some(planned) = plan_members(
            (&PLAN_RUNTIMES, runtime),
            (&shared, &members),
            on_step,
            stopped,
        )
        .await?
        else {
            return Ok(None);
        };
        for ((index, _), plan) in requests.iter().zip(planned) {
            plans[*index] = Some(plan);
        }
    }
    Ok(Some((group_plan(members, plans, PLAN_NOT_PRODUCED), None)))
}

/// Plan `members`, each a member's runtime request, with the group plan's `shared` fields: dealt in turn into one share per plan slot of `pool`, each share planned in one call. `runtime` plans the first share; each other share goes to an idle runtime of `pool`, taken without waiting, or once one is idle while the share is still unstarted, or to a runtime that finished its own share first, so the group never holds more runtimes than `pool` has and waits for none another slot is planning in. Each member is numbered across the group as it starts, its steps named after it, through `on_step`; each member's plan in the group's order, or `None` when stopped first. A borrowed runtime goes back to `pool` as soon as no share is left for it.
pub(crate) async fn plan_members(
    (pool, runtime): (&PlanRuntimes, &mpsc::Sender<LocationRuntimeRequest>),
    (shared, members): (&Value, &[Value]),
    on_step: impl Fn(&str),
    stopped: impl Future<Output = Result<(), ControlError>>,
) -> Result<Option<Vec<LocationPlan>>, ControlError> {
    let idle: usize = pool
        .idle
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .len();
    let slots: usize = pool.slots.load(Ordering::SeqCst).max(idle + 1);
    let count: usize = slots.min(members.len()).max(1);
    let mut unstarted: VecDeque<Vec<usize>> = (0..count)
        .map(|first| (first..members.len()).step_by(count).collect())
        .collect();
    let started: Cell<usize> = Cell::new(0);
    let total: usize = members.len();
    let call = |held, share: Vec<usize>| {
        let mut request: Value = shared.clone();
        request["members"] = share.iter().map(|index| members[*index].clone()).collect();
        plan_share(
            held,
            json!({GROUP_PLAN_REQUEST: request}),
            (share, total),
            (&started, &on_step),
        )
    };
    let mut calls = FuturesUnordered::new();
    calls.push(call(
        (runtime.clone(), None),
        unstarted.pop_front().unwrap_or_default(),
    ));
    let mut borrowed: usize = 0;
    while let Some(share) = unstarted.pop_front() {
        let lent: LentRuntimes<'_> = borrow_idle(pool, 1);
        let Some(requests) = lent.runtimes.first().map(|lent| lent.requests.clone()) else {
            unstarted.push_front(share);
            break;
        };
        borrowed += 1;
        calls.push(call((requests, Some(lent)), share));
    }
    drop(write_output(&[(
        Stream::Stderr,
        &format!(
            "Planning a group of {total} members in {count} shares on {} runtimes; {idle} of {slots} plan runtimes were idle, {} held by other slots.\n",
            borrowed + 1,
            slots - 1 - idle
        ),
    )]));
    let began: std::time::Instant = std::time::Instant::now();
    let mut picked_up: usize = 0;
    let mut plans: Vec<Option<LocationPlan>> = (0..members.len()).map(|_| None).collect();
    tokio::pin!(stopped);
    while !calls.is_empty() {
        let returned = pool.returned.notified();
        tokio::pin!(returned);
        returned.as_mut().enable();
        if let Some(share) = unstarted.pop_front() {
            let lent: LentRuntimes<'_> = borrow_idle(pool, 1);
            if let Some(requests) = lent.runtimes.first().map(|lent| lent.requests.clone()) {
                picked_up += 1;
                calls.push(call((requests, Some(lent)), share));
                continue;
            }
            unstarted.push_front(share);
        }
        tokio::select! {
            result = &mut stopped => { result?; return Ok(None); },
            Some((held, planned)) = calls.next() => {
                let (share, share_plans) = planned?;
                for (index, plan) in share.into_iter().zip(share_plans) {
                    plans[index] = Some(plan);
                }
                if let Some(share) = unstarted.pop_front() {
                    calls.push(call(held, share));
                }
            },
            () = &mut returned, if !unstarted.is_empty() => {},
        }
    }
    drop(write_output(&[(
        Stream::Stderr,
        &format!(
            "Planned a group of {total} members in {:.1} s; {picked_up} runtimes joined once idle.\n",
            began.elapsed().as_secs_f64()
        ),
    )]));
    Ok(Some(
        plans
            .into_iter()
            .map(|plan| plan.unwrap_or_else(|| without_diffs(plan_failure(PLAN_NOT_PRODUCED))))
            .collect(),
    ))
}

/// One runtime's share of a group plan, the members at `share` of `total`, planned in `held`'s runtime: each member it starts numbered by `started` across the group. A member's steps show only while no later member has started, so the member shown never goes back. The runtime, to plan another share or go back to its pool, and the share with its plans in its order.
async fn plan_share<'p>(
    held: SharePlanner<'p>,
    request: Value,
    (share, total): (Vec<usize>, usize),
    (started, on_step): (&Cell<usize>, &impl Fn(&str)),
) -> (
    SharePlanner<'p>,
    Result<(Vec<usize>, Vec<LocationPlan>), ControlError>,
) {
    let member: RefCell<String> = RefCell::new(PLANNING_STEP.to_owned());
    let number: Cell<usize> = Cell::new(0);
    let on_progress = |reported: &Value| {
        let numbered: Value = if reported["step"].is_string() {
            if number.get() != started.get() {
                return;
            }
            reported.clone()
        } else {
            started.set(started.get() + 1);
            number.set(started.get());
            json!({"member": started.get(), "of": total, "job": reported["job"]})
        };
        let (current, step): (String, String) = group_step(member.take(), &numbered);
        member.replace(current);
        on_step(&step);
    };
    let planned = run_group_plan(
        &held.0,
        request,
        (share.len(), on_progress),
        std::future::pending(),
    )
    .await
    .map(|plans| (share, plans.unwrap_or_default()));
    (held, planned)
}

/// The members whose plan of this copy can be reused, with their plans, and each other member as its runtime request, both by place in the group.
fn member_requests(
    (members, inputs): (&[PlanMember], &[Result<MemberInput, String>]),
    (generation, held, fresh): (i64, &PinnedCopy, bool),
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

/// The synced warehouse copy held for this generation, read again unless unchanged, pinned for the plan that reads it, or why it is unavailable. A copy the server says is unchanged but that another plan replaced meanwhile is read again in full.
pub(crate) async fn read_copy(
    options: &LocationServe,
    (client, session_id, generation): (&LocationWorkClient, Uuid, i64),
    consumption: bool,
) -> Result<Result<PinnedCopy, String>, ControlError> {
    let mut known: Option<HeldCopy> =
        held_copy(&HELD_COPY, (&options.target, generation), consumption);
    let read_consumption: bool = consumption || known.as_ref().is_some_and(|held| held.consumption);
    loop {
        let read = PreviewCopyRead {
            session_id,
            generation,
            consumption: read_consumption,
            known_version: known.as_ref().map(|held| held.version.clone()),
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
        match known.take() {
            Some(held) if copy.unchanged => {
                if let Some(pinned) = pin_held(&HELD_COPY, &held)? {
                    return Ok(Ok(pinned));
                }
            }
            _ => {
                return Ok(Ok(hold_copy(
                    &HELD_COPY,
                    options,
                    generation,
                    (copy, read_consumption),
                )?));
            }
        }
    }
}
