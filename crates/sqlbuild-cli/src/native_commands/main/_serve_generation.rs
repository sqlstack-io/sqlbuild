//! Coalesce source edits and retain the last good publication across isolated compiler failures.

use dagnet_server::platform::models::LocationWorkScope;
use dagnet_server::recall_delivery::main::run_recall_deliveries::run_recall_deliveries;

use std::future::Future;
use std::path::Path;

use futures_util::future::try_join_all;

use dagnet_server::platform::models::LocationWorkPoll;
use dagnet_store::store::errors::ControlError;
use sqlbuild_cache::project_snapshot::models::PathStamp;
use sqlbuild_orchestration::platform::models::LocationWorkClient;
use sqlbuild_orchestration::warehouse_metadata::models::WarehouseStateLocation;
use tokio::sync::{mpsc, watch};
use tokio::time::Instant;
use uuid::Uuid;

use crate::native_commands::_helpers::command::paths::{
    exclude_location_databases, location_watch, observe_location_inputs,
};

use crate::native_commands::_helpers::location::compile_turn::compile_turn;
use crate::native_commands::_helpers::location::execution::apply_dev_controls;
use crate::native_commands::_helpers::location::execution::next_turn;
use crate::native_commands::_helpers::location::held_copy::{HELD_COPY, release_copy};
use crate::native_commands::_helpers::location::plan_compiler::run_plan_compiler;
use crate::native_commands::_helpers::location::plan_runtimes::{PLAN_RUNTIMES, hold_runtimes};
use crate::native_commands::_helpers::location::plan_slots::{
    follow_plan_wakes, poll_counted, run_plan_slot, share_plan_inputs,
};
use crate::native_commands::_helpers::location::republish::start_republish;
use crate::native_commands::_helpers::location::sync_report::report_recovery;
use crate::native_commands::_helpers::location::work::next_work_check;
use crate::native_commands::constants::LOCATION_WORK_IDLE_POLL;
use crate::native_commands::main::_location_changed_build::report_changed_build;
use crate::native_commands::main::_location_compiler::run_location_compiler;
use crate::native_commands::main::_location_metadata::sync_location_metadata;
use crate::native_commands::main::_location_work::run_location_work;
use crate::native_commands::models::RecallDeliveries;
use crate::native_commands::models::{
    LocationMetadataSync, LocationRuntimeRequest, LocationServe, LocationWatch, LocationWorkTurn,
    PlanSlotClaims,
};
use crate::native_commands::types::{PlanInputsSender, WorkPolling};
use dagnet_commands::roles::main::shutdown_signal::shutdown_signal;

pub(super) async fn serve_generation(
    options: LocationServe,
    script: &Path,
    bearer: &str,
    (client, session_id): (LocationWorkClient, Uuid),
) -> Result<(), ControlError> {
    let poll = LocationWorkPoll {
        session_id,
        target: options.target.clone(),
        scope: LocationWorkScope::Work,
        held: Vec::new(),
    };
    let (requests, receiver) = mpsc::channel(1);
    let (inputs, slot_inputs) = watch::channel(None);
    let mut runtimes: Vec<mpsc::Sender<LocationRuntimeRequest>> = Vec::new();
    let mut planned: Vec<mpsc::Receiver<LocationRuntimeRequest>> = Vec::new();
    for _ in 0..options.plan_slots {
        let (runtime, requested) = mpsc::channel(1);
        runtimes.push(runtime);
        planned.push(requested);
    }
    let held = hold_runtimes(&PLAN_RUNTIMES, runtimes);
    let claims = PlanSlotClaims::default();
    let slot_poll = LocationWorkPoll {
        scope: LocationWorkScope::Plans,
        ..poll.clone()
    };
    let (republisher, controls) = dev_controls(options.dev_events);
    let serving = async {
        let _held = held;
        tokio::select! {
            result = watch_location(&options, script, (bearer, &client, (&poll, &claims.polling)), ((requests, &inputs), controls, &republisher)) => result,
            result = try_join_all((0..options.plan_slots).map(|_| run_plan_slot(
                (&options, script, &PLAN_RUNTIMES),
                (&client, &slot_poll, &claims),
                slot_inputs.clone(),
            ))) => result.map(drop),
            result = follow_plan_wakes(&client, &options.target, &claims) => result,
            result = location_heartbeats(|| report_location_health(&options, bearer, session_id, sqlbuild_orchestration::platform::models::LocationHealth::Heartbeat {})) => result,
            result = async {
                let mut trusted = options.clone();
                if let Some(checkout) = trusted.checkout.take() { trusted.project_dir = checkout.state_dir; }
                let mut deliveries = RecallDeliveries { options: &trusted, script, bearer, session_id };
                run_recall_deliveries(&mut deliveries, options.recall_delivery_seconds).await;
                Ok(())
            } => result,
        }
    };
    let (serving, compiler, planners) =
        tokio::join!(
            serving,
            run_location_compiler(
                &options,
                script,
                receiver,
                (&republisher, (bearer, session_id))
            ),
            try_join_all(planned.into_iter().map(|planned| run_plan_compiler(
                (&options, script),
                (planned, slot_inputs.clone())
            )))
        );
    release_copy(&HELD_COPY);
    serving.and(compiler).and(planners.map(drop))
}

async fn watch_location(
    options: &LocationServe,
    script: &Path,
    (bearer, client, (poll, polling)): (
        &str,
        &LocationWorkClient,
        (&LocationWorkPoll, &tokio::sync::Mutex<WorkRefusals>),
    ),
    ((requests, inputs), mut controls, republisher): (
        (mpsc::Sender<LocationRuntimeRequest>, &PlanInputsSender),
        watch::Receiver<DevControlState>,
        &watch::Sender<DevControlState>,
    ),
) -> Result<(), ControlError> {
    let mut watch = location_watch(&options.project_dir);
    let mut recompiles: u64 = 0;
    let mut compiled_inputs: Option<Vec<PathStamp>> = None;
    let mut deferred_sync: Option<(Vec<WarehouseStateLocation>, i64)> = None;
    let mut work_at = Instant::now() + LOCATION_WORK_IDLE_POLL;
    let mut published_generation = None;
    let mut metadata = None;
    let mut clock = location_clock();
    let stopped = shutdown_signal();
    tokio::pin!(stopped);
    if let Some(checkout) = &options.checkout {
        let generation = &checkout.generation;
        {
            let Some(settled) =
                crate::native_commands::_helpers::location::execution::settle_publication(
                    (options, script, (bearer, poll.session_id)),
                    (
                        (checkout.locations.clone(), *generation),
                        true,
                        sqlbuild_orchestration::platform::models::ConnectionCheckTrigger::Startup,
                    ),
                    (watch, metadata),
                    stopped.as_mut(),
                )
                .await?
            else {
                return Ok(());
            };
            (watch, metadata, _) = settled;
        }
        watch.calendar_snapshot = checkout.calendar_snapshot;
        published_generation = Some(*generation);
        watch.attempted = Some(watch.observed.clone());
    }
    loop {
        if let Some(result) = next_turn(
            &mut clock,
            (published_generation, &watch, &metadata),
            stopped.as_mut(),
        )
        .await
        {
            return result;
        }
        let ready;
        if options.checkout.is_some() {
            ready = false;
        } else {
            let Some(applied) = apply_dev_controls(
                (options, script, (bearer, poll.session_id)),
                (*controls.borrow_and_update(), recompiles),
                (watch, metadata, deferred_sync),
                stopped.as_mut(),
            )
            .await?
            else {
                return Ok(());
            };
            (recompiles, (watch, metadata, deferred_sync)) = applied;
            (watch, ready) = observe_location_inputs(&options.project_dir, watch);
        }
        let current: bool = !ready && watch.attempted.as_ref() == Some(&watch.observed);
        share_plan_inputs(inputs, published_generation.filter(|_| current), &watch);
        if !ready {
            let connected: bool =
                options.checkout.is_some() || controls.borrow().warehouse == Some(true);
            let Some(idle) = poll_location(
                (options, script, (&requests, connected)),
                (client, (poll, polling), (published_generation, republisher)),
                (watch, work_at, metadata),
                stopped.as_mut(),
            )
            .await?
            else {
                return Ok(());
            };
            (watch, work_at, metadata) = idle;
            continue;
        }
        let Some(turn) = compile_turn(
            ((options, script), (bearer, client, poll), &requests),
            ((watch, metadata, deferred_sync), compiled_inputs),
            (&mut controls, stopped.as_mut()),
        )
        .await?
        else {
            return Ok(());
        };
        (
            ((watch, metadata, deferred_sync), compiled_inputs),
            published_generation,
        ) = turn;
    }
}

/// Named work and metadata share one idle turn; what changed is planned after a sync completes.
async fn poll_location(
    (options, script, (runtime, connected)): (
        &LocationServe,
        &Path,
        (&mpsc::Sender<LocationRuntimeRequest>, bool),
    ),
    (client, (poll, polling), (generation, republisher)): WorkPolling<'_>,
    (mut watch, mut work_at, mut metadata): (LocationWatch, Instant, Option<LocationMetadataSync>),
    stopped: impl Future<Output = Result<(), ControlError>>,
) -> Result<Option<(LocationWatch, Instant, Option<LocationMetadataSync>)>, ControlError> {
    tokio::pin!(stopped);
    let current: bool = watch.attempted.as_ref() == Some(&watch.observed);
    if current {
        if Instant::now() >= work_at {
            if let (Some(snapshot), Some(_)) = (watch.calendar_snapshot, generation) {
                tokio::select! {
                    result = &mut stopped => { result?; return Ok(None); },
                    () = crate::native_commands::_helpers::location::calendars::renew_calendar((options, script), (client, poll.session_id), snapshot) => {},
                }
            }
            let poll = LocationWorkPoll {
                scope: match generation {
                    Some(_) => LocationWorkScope::Work,
                    None => LocationWorkScope::RepublishOnly,
                },
                ..poll.clone()
            };
            let (claim, refusals) = tokio::select! {
                result = &mut stopped => { result?; return Ok(None); },
                polled = poll_counted(client, &poll, polling) => polled?,
            };
            watch.refusals = refusals;
            let turn = match claim {
                Some(claim) => {
                    let Some(turn) = run_location_work(
                        (options, script, (runtime, connected)),
                        (
                            client,
                            poll.session_id,
                            (
                                &watch.rules,
                                (&watch.local_files, &watch.output_folders),
                                &watch.observed.0,
                            ),
                        ),
                        (claim, generation, &mut watch.refusals),
                        stopped.as_mut(),
                    )
                    .await?
                    else {
                        return Ok(None);
                    };
                    turn
                }
                None => LocationWorkTurn::default(),
            };
            work_at = next_work_check(&turn, Instant::now());
            watch = start_republish(republisher, turn.republish, watch);
            watch = exclude_location_databases(&options.project_dir, turn.files, watch);
            if turn.sync
                && let Some(state) = metadata.as_mut()
            {
                state.request_sync();
            }
        }
        if generation.is_some()
            && let Some(state) = metadata.take()
        {
            let syncing = !state.idle;
            metadata = sync_location_metadata(
                state,
                (options, script, &watch),
                (client, poll),
                stopped.as_mut(),
            )
            .await?;
            let Some(state) = metadata.as_mut() else {
                return Ok(None);
            };
            let unsynced: bool = state.locations.is_empty();
            let completed: bool = syncing && state.idle && !state.halted;
            report_recovery(state, completed);
            if (completed || unsynced) && state.take_replan() {
                let Some(reported) = report_changed_build(
                    (options, runtime, &watch),
                    (client, poll.session_id, state.generation),
                    stopped.as_mut(),
                )
                .await?
                else {
                    return Ok(None);
                };
                if !unsynced {
                    state.planned(reported);
                }
            }
        }
    }
    Ok(Some((watch, work_at, metadata)))
}
use crate::native_commands::_helpers::location::execution::report_location_health;
use dagnet_commands::location::main::{
    dev_controls::dev_controls, location_clock::location_clock,
    location_heartbeats::location_heartbeats,
};
use dagnet_commands::location::models::DevControlState;

use dagnet_commands::location::models::WorkRefusals;
