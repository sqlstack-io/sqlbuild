//! A requested plan runs in the location's runtime interpreter on frozen node keys, from the synced copy.

use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;

use chrono::{DateTime, Utc};
use serde_json::json;
use sqlbuild_orchestration::platform::constants::{PLAN_MEMBER_DIFF_SEPARATOR, PLAN_MEMBERS_KEY};
use sqlbuild_orchestration::platform::models::{LocationWorkClient, PlanMember, WorkProgressPings};
use sqlbuild_orchestration::store::errors::ControlError;
use sqlbuild_orchestration::warehouse_metadata::models::PreviewCopyRead;
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::native_commands::_helpers::location::execution::{plan_failure, without_diffs};
use crate::native_commands::_helpers::location::held_copy::{HELD_COPY, held_copy, hold_copy};
use crate::native_commands::_helpers::location::plan_document::bounded_plan;
use crate::native_commands::_helpers::location::plan_request::{
    given_and_changes, plan_arguments, run_plan, selected_names,
};
use crate::native_commands::_helpers::location::plan_reuse::{PLAN_REUSE, reused_plan};
use crate::native_commands::constants::PLANNING_STEP;
use crate::native_commands::models::{
    HeldCopy, LocationRuntimeRequest, LocationServe, PlanKey, PlanToKeep,
};
use crate::native_commands::types::{LocationPlan, LocationPlanDiffs};
use crate::native_commands::types::{PlanSelection, PlanSettings};

/// The plan with what to keep once its checks pass, an `{"error": ...}` report, or `None` when stopped first; a group's plan holds each member planned on its own in the group's order, its diffs stored under its name, bounded as one plan is, and is never kept.
pub(super) async fn plan_location(
    (options, runtime): (&LocationServe, &mpsc::Sender<LocationRuntimeRequest>),
    ((selection, members), settings, fresh): (
        (PlanSelection<'_>, &[PlanMember]),
        PlanSettings<'_>,
        bool,
    ),
    copy: ((&LocationWorkClient, Uuid, i64), Option<&WorkProgressPings>),
    stopped: impl Future<Output = Result<(), ControlError>>,
) -> Result<Option<(LocationPlan, Option<PlanToKeep>)>, ControlError> {
    if members.is_empty() {
        return plan_one(
            (options, runtime),
            (selection, settings, (fresh, &BTreeSet::new())),
            copy,
            stopped,
        )
        .await;
    }
    let mut stopped = std::pin::pin!(stopped);
    let mut planned: Vec<serde_json::Value> = Vec::new();
    let mut diffs: LocationPlanDiffs = BTreeMap::new();
    for member in members {
        let selection: PlanSelection<'_> = (&member.selection, &member.jobs);
        let Some(((document, member_diffs), _)) = plan_one(
            (options, runtime),
            (selection, settings, (fresh, &member.upstream)),
            copy,
            stopped.as_mut(),
        )
        .await?
        else {
            return Ok(None);
        };
        diffs.extend(member_diffs.into_iter().map(|(model, diff)| {
            (
                format!("{}{PLAN_MEMBER_DIFF_SEPARATOR}{model}", member.job),
                diff,
            )
        }));
        planned.push(json!({"job": member.job, "stage": member.stage, "document": document}));
    }
    Ok(Some((
        bounded_plan((json!({PLAN_MEMBERS_KEY: planned}), diffs)),
        None,
    )))
}

/// One build's plan with what to keep once its checks pass, an `{"error": ...}` report, or `None` when stopped first; `upstream` names the nodes earlier group members build, which it counts as built.
async fn plan_one(
    (options, runtime): (&LocationServe, &mpsc::Sender<LocationRuntimeRequest>),
    ((selection, jobs), (settings, given), (fresh, upstream)): (
        PlanSelection<'_>,
        PlanSettings<'_>,
        (bool, &BTreeSet<String>),
    ),
    ((client, session_id, generation), pings): (
        (&LocationWorkClient, Uuid, i64),
        Option<&WorkProgressPings>,
    ),
    stopped: impl Future<Output = Result<(), ControlError>>,
) -> Result<Option<(LocationPlan, Option<PlanToKeep>)>, ControlError> {
    let (argv, select) = match plan_arguments(options, settings)
        .and_then(|argv| Ok((argv, selected_names(selection, jobs)?)))
    {
        Ok(planned) => planned,
        Err(message) => return Ok(Some((without_diffs(plan_failure(&message)), None))),
    };
    let (given, consumption): (BTreeSet<String>, bool) = given_and_changes((settings, given), jobs);
    let held: Option<HeldCopy> = held_copy(&HELD_COPY, (&options.target, generation), consumption);
    let read_consumption: bool = consumption || held.as_ref().is_some_and(|held| held.consumption);
    let read = PreviewCopyRead {
        session_id,
        generation,
        consumption: read_consumption,
        known_version: held.as_ref().map(|held| held.version.clone()),
    };
    let copy = match client.preview_copy(&options.target, &read).await {
        Ok(copy) => copy,
        Err(error) => {
            return Ok(Some((
                without_diffs(plan_failure(&format!(
                    "the synced warehouse copy is unavailable: {error}"
                ))),
                None,
            )));
        }
    };
    let planned: HeldCopy = match held {
        Some(held) if copy.unchanged => held,
        _ => hold_copy(&HELD_COPY, options, generation, (copy, read_consumption))?,
    };
    let key: PlanKey = PlanKey {
        argv: argv.clone(),
        select: select.clone(),
        consumption: planned.consumption,
        jobs: jobs.clone(),
        given: given.clone(),
        upstream: upstream.clone(),
    };
    let planned_at: DateTime<Utc> = Utc::now();
    if !fresh
        && let Some(reused) = reused_plan(
            &PLAN_REUSE,
            (generation, &planned.version),
            &key,
            planned_at,
        )
    {
        return Ok(Some((reused, None)));
    }
    let request = json!({"plan": {
        "argv": argv,
        "select": select,
        "copy": planned.path.to_string_lossy(),
        "version": planned.version,
        "consumption": planned.consumption,
        "jobs": jobs,
        "given": given,
        "upstream": upstream,
        "project_dir": options.project_dir,
        "target": options.target,
    }});
    let keep = PlanToKeep {
        generation,
        version: planned.version,
        key,
        planned_at,
    };
    if let Some(pings) = pings {
        pings.set_step(PLANNING_STEP);
    }
    Ok(run_plan(runtime, request, stopped)
        .await?
        .map(|plan| (plan, Some(keep))))
}
