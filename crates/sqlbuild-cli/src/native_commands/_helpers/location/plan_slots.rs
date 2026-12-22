//! Plan slots share the inputs a published generation compiled and take turns claiming the plans no other slot holds, each planning in a runtime it takes from the location's plan runtimes.

use std::path::Path;
use std::sync::{Arc, PoisonError};

use dagnet_server::platform::models::LocationWorkPoll;
use dagnet_store::store::errors::ControlError;
use sqlbuild_orchestration::platform::models::{LocationWorkClaim, LocationWorkClient};
use tokio::sync::watch;

use crate::native_commands::_helpers::location::plan_runtimes::{lend_runtime, start_polling};
use crate::native_commands::constants::{LOCATION_WORK_IDLE_POLL, WORK_WAKE_RETRY};
use crate::native_commands::main::_location_work::run_location_work;
use crate::native_commands::models::{
    LentRuntimes, LocationServe, LocationWatch, PlanRuntimes, PlanSlotClaims, PlanSlotInputs,
};
use crate::native_commands::types::PlanInputsSender;
use dagnet_commands::location::main::poll_work::poll_work;

/// Claim and plan one queued plan at a time while a generation is published, in a runtime of `runtimes` taken before claiming and given back after, counted as polling while it claims; a slot that finds no runtime idle, because a group plan borrowed them, waits and claims nothing. A claimed plan is checked against the inputs current once it is claimed, not those from before the wait, and is superseded when no generation serves them by then.
pub(crate) async fn run_plan_slot(
    (options, script, runtimes): (&LocationServe, &Path, &PlanRuntimes),
    (client, poll, claims): (&LocationWorkClient, &LocationWorkPoll, &PlanSlotClaims),
    mut inputs: watch::Receiver<Option<Arc<PlanSlotInputs>>>,
) -> Result<(), ControlError> {
    let mut reports = WorkRefusals::default();
    let mut wakes = claims.wakes.subscribe();
    loop {
        let started: Option<Arc<PlanSlotInputs>> = inputs.borrow_and_update().clone();
        let claim = match started {
            Some(started) => {
                let lent: LentRuntimes<'_> = lend_runtime(runtimes).await;
                let _polling = start_polling(runtimes);
                match claim_plan(client, poll, claims).await? {
                    Some(claim) => {
                        let latest: Option<Arc<PlanSlotInputs>> =
                            inputs.borrow_and_update().clone();
                        let generation: Option<i64> =
                            latest.as_ref().map(|latest| latest.generation);
                        Some((latest.unwrap_or(started), generation, claim, lent))
                    }
                    None => None,
                }
            }
            None => None,
        };
        let Some((current, generation, claim, lent)) = claim else {
            tokio::select! {
                changed = inputs.changed() => changed.map_err(|_| ControlError::Invalid("location watcher stopped".into()))?,
                () = tokio::time::sleep_until(next_poll(claims)) => {},
                _ = wakes.changed() => {},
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
            (claim, generation, &mut reports),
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

/// Wakes idle plan slots each time the server says work was queued for this location, following its change feed again once it ends; a notice the feed misses leaves the plan to the slots' idle poll.
pub(crate) async fn follow_plan_wakes(
    client: &LocationWorkClient,
    target: &str,
    claims: &PlanSlotClaims,
) -> Result<(), ControlError> {
    let wake = || {
        let mut idle_until = claims
            .idle_until
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *idle_until = None;
        claims.wakes.send_modify(|count| *count += 1);
    };
    loop {
        if client.follow_work_wakes(target, wake).await.is_err() {
            tokio::time::sleep(WORK_WAKE_RETRY).await;
        }
    }
}

/// When a slot that claimed nothing asks again: once the slots' shared idle deadline passes, or an idle interval from now when none is pending.
fn next_poll(claims: &PlanSlotClaims) -> tokio::time::Instant {
    let now = tokio::time::Instant::now();
    claims
        .idle_until
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .filter(|until| *until > now)
        .unwrap_or(now + LOCATION_WORK_IDLE_POLL)
}

/// The next queued plan no other slot holds, which this slot then holds; slots take turns, so two never claim one plan. A slot asks nothing within the idle interval after any slot's poll found no plan, unless the location was woken while that poll was under way.
async fn claim_plan(
    client: &LocationWorkClient,
    poll: &LocationWorkPoll,
    claims: &PlanSlotClaims,
) -> Result<Option<LocationWorkClaim>, ControlError> {
    let mut refusals = claims.polling.lock().await;
    let idle_until: Option<tokio::time::Instant> = *claims
        .idle_until
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if idle_until.is_some_and(|until| tokio::time::Instant::now() < until) {
        return Ok(None);
    }
    let held = claims
        .held
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let poll = LocationWorkPoll {
        held,
        ..poll.clone()
    };
    let woken: u64 = *claims.wakes.borrow();
    let (claim, counted) = poll_work(client.poll(&poll), *refusals).await?;
    *refusals = counted;
    let mut idle_until = claims
        .idle_until
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    *idle_until = (claim.is_none() && *claims.wakes.borrow() == woken)
        .then(|| tokio::time::Instant::now() + LOCATION_WORK_IDLE_POLL);
    drop(idle_until);
    if let Some(claim) = &claim {
        claims
            .held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(claim.request.request_id);
    }
    Ok(claim)
}

/// The location's named work, requested holding `polling`, the refusals its work loop and plan slots count together so a refusal is logged once for all of them, and the refusals after the server's answer.
pub(crate) async fn poll_counted(
    client: &LocationWorkClient,
    poll: &LocationWorkPoll,
    polling: &tokio::sync::Mutex<WorkRefusals>,
) -> Result<(Option<LocationWorkClaim>, WorkRefusals), ControlError> {
    let mut refusals = polling.lock().await;
    let (claim, counted) = poll_work(client.poll(poll), *refusals).await?;
    *refusals = counted;
    Ok((claim, counted))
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

use dagnet_commands::location::models::WorkRefusals;
