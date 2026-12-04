//! A group's requested plan: each member planned on its own, as the group's run builds it.

use std::collections::BTreeMap;
use std::future::Future;

use serde_json::json;
use sqlbuild_orchestration::platform::constants::{PLAN_MEMBER_DIFF_SEPARATOR, PLAN_MEMBERS_KEY};
use sqlbuild_orchestration::platform::models::{LocationWorkClient, PlanMember, WorkProgressPings};
use sqlbuild_orchestration::store::errors::ControlError;
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::native_commands::_helpers::location::plan_document::bounded_plan;
use crate::native_commands::main::_location_plan::plan_location;
use crate::native_commands::models::{LocationRuntimeRequest, LocationServe, PlanToKeep};
use crate::native_commands::types::{LocationPlan, LocationPlanDiffs, PlanSelection, PlanSettings};

/// A group's plan: each member planned on its own in the group's order, its diffs stored under its name, bounded as one plan is; `None` when stopped first.
pub(super) async fn plan_members(
    (options, runtime): (&LocationServe, &mpsc::Sender<LocationRuntimeRequest>),
    (members, settings, fresh): (&[PlanMember], PlanSettings<'_>, bool),
    copy: ((&LocationWorkClient, Uuid, i64), Option<&WorkProgressPings>),
    stopped: impl Future<Output = Result<(), ControlError>>,
) -> Result<Option<(LocationPlan, Option<PlanToKeep>)>, ControlError> {
    let mut stopped = std::pin::pin!(stopped);
    let mut planned: Vec<serde_json::Value> = Vec::new();
    let mut diffs: LocationPlanDiffs = BTreeMap::new();
    for member in members {
        let selection: PlanSelection<'_> = (&member.selection, &member.jobs);
        let Some(((document, member_diffs), _)) = plan_location(
            (options, runtime),
            (selection, settings, fresh),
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
