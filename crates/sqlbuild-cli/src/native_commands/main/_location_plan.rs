//! A requested plan runs in the location's runtime interpreter on frozen node keys, from the synced copy.

use std::collections::BTreeSet;
use std::future::Future;

use chrono::{DateTime, Utc};
use dagnet_server::platform::models::WorkProgressPings;
use dagnet_store::store::errors::ControlError;
use serde_json::{Value, json};
use sqlbuild_orchestration::platform::models::{LocationWorkClient, PlanMember};
use sqlbuild_orchestration::runs::models::RunCommand;
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::native_commands::_helpers::location::execution::{plan_failure, without_diffs};
use crate::native_commands::_helpers::location::group_plan::{member_input, plan_group, read_copy};
use crate::native_commands::_helpers::location::plan_request::run_plan;
use crate::native_commands::_helpers::location::plan_reuse::{PLAN_REUSE, reused_plan};
use crate::native_commands::_helpers::location::published_sets::{PUBLISHED_SETS, published_sets};
use crate::native_commands::constants::PLANNING_STEP;
use crate::native_commands::models::{
    LocationRuntimeRequest, LocationServe, MemberInput, PinnedCopy, PlanKey, PlanToKeep,
};
use crate::native_commands::types::LocationPlan;
use crate::native_commands::types::{PlanSelection, PlanSettings};

/// The plan with what to keep once its checks pass, an `{"error": ...}` report, or `None` when stopped first; a group's plan holds each member planned on its own in the group's order, its diffs stored under its name, bounded as one plan is, and is never kept.
pub(super) async fn plan_location(
    (options, runtime): (&LocationServe, &mpsc::Sender<LocationRuntimeRequest>),
    ((selection, members), settings, (fresh, previews, live)): (
        (PlanSelection<'_>, &[PlanMember]),
        PlanSettings<'_>,
        (bool, RunCommand, bool),
    ),
    copy: ((&LocationWorkClient, Uuid, i64), Option<&WorkProgressPings>),
    stopped: impl Future<Output = Result<(), ControlError>>,
) -> Result<Option<(LocationPlan, Option<PlanToKeep>)>, ControlError> {
    if members.is_empty() {
        return plan_one(
            (options, runtime),
            (
                selection,
                settings,
                (fresh, &BTreeSet::new(), (previews, live)),
            ),
            copy,
            stopped,
        )
        .await;
    }
    plan_group(
        (options, runtime),
        (members, settings, fresh),
        copy,
        stopped,
    )
    .await
}

/// One plan, of a build or of what a clone or janitor would do, with what to keep once its checks pass, an `{"error": ...}` report, or `None` when stopped first; a clone plans from the synced copy unless asked to plan `live`, and a janitor from the live warehouse, neither ever from a kept plan; `upstream` names the nodes earlier group members build, which a build's plan counts as built.
async fn plan_one(
    (options, runtime): (&LocationServe, &mpsc::Sender<LocationRuntimeRequest>),
    ((selection, jobs), (settings, given), (fresh, upstream, (previews, live))): (
        PlanSelection<'_>,
        PlanSettings<'_>,
        (bool, &BTreeSet<String>, (RunCommand, bool)),
    ),
    ((client, session_id, generation), pings): (
        (&LocationWorkClient, Uuid, i64),
        Option<&WorkProgressPings>,
    ),
    stopped: impl Future<Output = Result<(), ControlError>>,
) -> Result<Option<(LocationPlan, Option<PlanToKeep>)>, ControlError> {
    let on_step = |reported: &Value| {
        if let (Some(pings), Some(step)) = (pings, reported["step"].as_str()) {
            pings.set_step(step);
        }
    };
    let MemberInput {
        argv,
        select,
        given,
        consumption,
    } = match member_input(options, (selection, jobs), (settings, given), previews) {
        Ok(input) => input,
        Err(message) => return Ok(Some((without_diffs(plan_failure(&message)), None))),
    };
    tokio::pin!(stopped);
    let from_copy: bool = previews == RunCommand::Build || (previews == RunCommand::Clone && !live);
    let planned: Option<PinnedCopy> = if from_copy {
        match read_copy(
            options,
            ((client, session_id, generation), pings),
            consumption,
            stopped.as_mut(),
        )
        .await?
        {
            Some(Ok(planned)) => Some(planned),
            Some(Err(message)) => return Ok(Some((without_diffs(plan_failure(&message)), None))),
            None => return Ok(None),
        }
    } else {
        None
    };
    if previews != RunCommand::Build {
        let mut request = json!({"plan": {
            "argv": argv,
            "select": select,
            "previews": previews,
            "project_dir": options.project_dir,
            "target": options.target,
            "stop_marker": pings.map(|pings| &pings.stop_marker),
        }});
        if let Some(planned) = &planned {
            request["plan"]["copy"] = json!(planned.path.to_string_lossy());
            request["plan"]["version"] = json!(planned.version);
            request["plan"]["consumption"] = json!(planned.consumption);
        }
        if let Some(pings) = pings {
            pings.set_step(PLANNING_STEP);
        }
        // The pinned copy stays until the plan answers, as the runtime reads its file.
        let plan = run_plan(runtime, request, on_step, stopped).await?;
        drop(planned);
        return Ok(plan.map(|plan| (plan, None)));
    }
    let Some(planned) = planned else {
        return Ok(None);
    };
    let key: PlanKey = PlanKey {
        argv: argv.clone(),
        select: select.clone(),
        selection: selection.clone(),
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
        "selection": selection,
        "copy": planned.path.to_string_lossy(),
        "version": planned.version,
        "consumption": planned.consumption,
        "jobs": jobs,
        "given": given,
        "upstream": upstream,
        "generation": generation,
        "discovered": published_sets(&PUBLISHED_SETS, generation).as_deref(),
        "project_dir": options.project_dir,
        "target": options.target,
        "stop_marker": pings.map(|pings| &pings.stop_marker),
    }});
    let keep = PlanToKeep {
        generation,
        version: planned.version.clone(),
        key,
        planned_at,
    };
    if let Some(pings) = pings {
        pings.set_step(PLANNING_STEP);
    }
    Ok(run_plan(runtime, request, on_step, stopped)
        .await?
        .map(|plan| (plan, Some(keep))))
}
