//! Plan slots share the inputs a published generation compiled and take turns claiming the plans no other slot holds, each planning in a runtime it takes from the location's plan runtimes.

use std::path::Path;
use std::sync::{Arc, PoisonError};

use sqlbuild_orchestration::platform::models::{
    LocationWorkClaim, LocationWorkClient, LocationWorkPoll,
};
use sqlbuild_orchestration::store::errors::ControlError;
use tokio::sync::watch;

use crate::native_commands::_helpers::location::plan_runtimes::lend_runtime;
use crate::native_commands::_helpers::location::work::poll_work;
use crate::native_commands::constants::LOCATION_WORK_IDLE_POLL;
use crate::native_commands::main::_location_work::run_location_work;
use crate::native_commands::models::{
    LentRuntimes, LocationServe, LocationWatch, PlanRuntimes, PlanSlotClaims, PlanSlotInputs,
    WorkRefusals,
};
use crate::native_commands::types::PlanInputsSender;

/// The location's failed work requests in a row, shared by its work loop and plan slots: each request is made holding it, so the location logs each reason once however many slots poll.
pub(crate) static WORK_REFUSALS: tokio::sync::Mutex<WorkRefusals> =
    tokio::sync::Mutex::const_new(WorkRefusals::NONE);

/// Claim and plan one queued plan at a time while a generation is published and its inputs are current, in a runtime of `runtimes` taken before claiming and given back after; a slot that finds no runtime idle, because a group plan borrowed them, waits and claims nothing.
pub(crate) async fn run_plan_slot(
    (options, script, runtimes): (&LocationServe, &Path, &PlanRuntimes),
    (client, poll, claims): (&LocationWorkClient, &LocationWorkPoll, &PlanSlotClaims),
    mut inputs: watch::Receiver<Option<Arc<PlanSlotInputs>>>,
) -> Result<(), ControlError> {
    let mut refusals: WorkRefusals = WorkRefusals::NONE;
    loop {
        let current: Option<Arc<PlanSlotInputs>> = inputs.borrow_and_update().clone();
        let claim: Option<(Arc<PlanSlotInputs>, LocationWorkClaim, LentRuntimes<'_>)> =
            match current {
                Some(current) => {
                    let lent: LentRuntimes<'_> = lend_runtime(runtimes).await;
                    let claimed: Option<LocationWorkClaim>;
                    (claimed, refusals) =
                        claim_plan((client, poll, claims), &WORK_REFUSALS).await?;
                    claimed.map(|claim| (current, claim, lent))
                }
                None => None,
            };
        let Some((current, claim, lent)) = claim else {
            tokio::select! {
                changed = inputs.changed() => changed.map_err(|_| ControlError::Invalid("location watcher stopped".into()))?,
                () = tokio::time::sleep(LOCATION_WORK_IDLE_POLL) => {},
            }
            continue;
        };
        let request_id = claim.request.request_id;
        let turn = run_location_work(
            (options, script, (&lent.runtimes[0].requests, false)),
            (
                client,
                poll.session_id,
                (
                    &current.rules,
                    (&current.local_files, &current.output_folders),
                    &current.observed,
                ),
            ),
            (claim, Some(current.generation), &mut refusals),
            std::future::pending(),
        )
        .await;
        drop(lent);
        claims
            .held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|held| *held != request_id);
        turn?;
    }
}

/// The next queued plan no other slot holds, which this slot then holds, and the location's refusals after the server's answer; slots take turns, so two never claim one plan.
async fn claim_plan(
    (client, poll, claims): (&LocationWorkClient, &LocationWorkPoll, &PlanSlotClaims),
    shared: &tokio::sync::Mutex<WorkRefusals>,
) -> Result<(Option<LocationWorkClaim>, WorkRefusals), ControlError> {
    let mut refusals = shared.lock().await;
    let held = claims
        .held
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let poll = LocationWorkPoll {
        held,
        ..poll.clone()
    };
    let claim: Option<LocationWorkClaim>;
    (claim, *refusals) = poll_work(client, &poll, *refusals).await?;
    if let Some(claim) = &claim {
        claims
            .held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(claim.request.request_id);
    }
    Ok((claim, *refusals))
}

/// The location's named work, requested holding the location's `shared` refusals, and the refusals after the server's answer.
pub(crate) async fn poll_location_work(
    (client, poll): (&LocationWorkClient, &LocationWorkPoll),
    shared: &tokio::sync::Mutex<WorkRefusals>,
) -> Result<(Option<LocationWorkClaim>, WorkRefusals), ControlError> {
    let mut refusals = shared.lock().await;
    let claim: Option<LocationWorkClaim>;
    (claim, *refusals) = poll_work(client, poll, *refusals).await?;
    Ok((claim, *refusals))
}

/// Share the inputs plan slots plan against: the published `generation` and the watch's current files, or nothing while no generation serves them.
pub(crate) fn share_plan_inputs(
    inputs: &PlanInputsSender,
    generation: Option<i64>,
    watch: &LocationWatch,
) {
    inputs.send_if_modified(|shared| {
        let unchanged: bool = match (generation, shared.as_deref()) {
            (None, None) => true,
            (Some(generation), Some(shared)) => {
                shared.generation == generation
                    && shared.observed == watch.observed.0
                    && shared.local_files == watch.local_files
                    && shared.output_folders == watch.output_folders
            }
            _ => false,
        };
        if unchanged {
            return false;
        }
        *shared = generation.map(|generation| {
            Arc::new(PlanSlotInputs {
                generation,
                rules: watch.rules.clone(),
                local_files: watch.local_files.clone(),
                output_folders: watch.output_folders.clone(),
                observed: watch.observed.0.clone(),
            })
        });
        true
    });
}
