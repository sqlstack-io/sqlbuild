//! Plan slots share the inputs a published generation compiled and take turns claiming the plans no other slot holds.

use std::path::Path;
use std::sync::{Arc, PoisonError};

use sqlbuild_orchestration::platform::models::{
    LocationWorkClaim, LocationWorkClient, LocationWorkPoll,
};
use sqlbuild_orchestration::store::errors::ControlError;
use tokio::sync::{mpsc, watch};

use crate::native_commands::_helpers::location::work::claimed;
use crate::native_commands::constants::LOCATION_WORK_IDLE_POLL;
use crate::native_commands::main::_location_work::run_location_work;
use crate::native_commands::models::{
    LocationRuntimeRequest, LocationServe, LocationWatch, PlanSlotClaims, PlanSlotInputs,
};
use crate::native_commands::types::PlanInputsSender;

/// Claim and plan one queued plan at a time while a generation is published and its inputs are current.
pub(crate) async fn run_plan_slot(
    (options, script, runtime): (&LocationServe, &Path, mpsc::Sender<LocationRuntimeRequest>),
    (client, poll, claims): (&LocationWorkClient, &LocationWorkPoll, &PlanSlotClaims),
    mut inputs: watch::Receiver<Option<Arc<PlanSlotInputs>>>,
) -> Result<(), ControlError> {
    loop {
        let current: Option<Arc<PlanSlotInputs>> = inputs.borrow_and_update().clone();
        let claim: Option<(Arc<PlanSlotInputs>, LocationWorkClaim)> = match current {
            Some(current) => claim_plan(client, poll, claims)
                .await?
                .map(|claim| (current, claim)),
            None => None,
        };
        let Some((current, claim)) = claim else {
            tokio::select! {
                changed = inputs.changed() => changed.map_err(|_| ControlError::Invalid("location watcher stopped".into()))?,
                () = tokio::time::sleep(LOCATION_WORK_IDLE_POLL) => {},
            }
            continue;
        };
        let request_id = claim.request.request_id;
        let turn = run_location_work(
            (options, script, (&runtime, false)),
            (
                client,
                poll.session_id,
                (
                    &current.rules,
                    (&current.local_files, &current.output_folders),
                    &current.observed,
                ),
            ),
            (claim, Some(current.generation)),
            std::future::pending(),
        )
        .await;
        claims
            .held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|held| *held != request_id);
        turn?;
    }
}

/// The next queued plan no other slot holds, which this slot then holds; slots take turns, so two never claim one plan.
async fn claim_plan(
    client: &LocationWorkClient,
    poll: &LocationWorkPoll,
    claims: &PlanSlotClaims,
) -> Result<Option<LocationWorkClaim>, ControlError> {
    let _turn = claims.polling.lock().await;
    let held = claims
        .held
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let poll = LocationWorkPoll {
        held,
        ..poll.clone()
    };
    let claim: Option<LocationWorkClaim> = claimed(client.poll(&poll).await)?;
    if let Some(claim) = &claim {
        claims
            .held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(claim.request.request_id);
    }
    Ok(claim)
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
