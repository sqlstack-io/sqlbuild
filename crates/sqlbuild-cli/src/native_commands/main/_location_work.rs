//! Named outbound work shares the watcher's generation boundary, never its interpreter.

use std::future::Future;
use std::path::{Path, PathBuf};

use dagnet_server::platform::models::WorkProgressPings;
use dagnet_store::store::errors::ControlError;
use sqlbuild_orchestration::platform::main::work::start_work_progress::start_work_progress;
use sqlbuild_orchestration::platform::models::{
    LocationWork, LocationWorkClaim, LocationWorkClient, LocationWorkOutcome, LocationWorkResult,
};
use tokio::sync::mpsc;
use uuid::Uuid;

use dagnet_commands::terminal::main::write_output::write_output;

use crate::native_commands::_helpers::location::execution::check_location_connection;
use crate::native_commands::_helpers::location::plan_reuse::keep_plan;
use crate::native_commands::_helpers::location::preview::run_location_preview;
use crate::native_commands::_helpers::location::republish::republish_turn;
use crate::native_commands::_helpers::location::sensor_function::run_sensor_function;
use crate::native_commands::_helpers::location::work::files_unchanged;
use crate::native_commands::constants::{READING_COPY_STEP, REPUBLISH_WAITING_STEP};
use crate::native_commands::main::_location_plan::plan_location;
use crate::native_commands::models::{
    LocationRuntimeRequest, LocationServe, LocationWorkTurn, PlanToKeep,
};
use crate::native_commands::types::{LocationRuntime, WatchedFiles};
use dagnet_commands::argv::models::Stream;

/// Perform claimed work and report its result, retrying the exact completed result without rerunning it, and counting `refusals` of its report; `None` when stopped first, and a turn's `sync` asks the metadata loop to sync.
pub(crate) async fn run_location_work(
    (options, script, (runtime, connected)): LocationRuntime<'_>,
    (client, session_id, watched): (&LocationWorkClient, Uuid, WatchedFiles<'_>),
    (claim, generation, refusals): (LocationWorkClaim, Option<i64>, &mut WorkRefusals),
    stopped: impl Future<Output = Result<(), ControlError>>,
) -> Result<Option<LocationWorkTurn>, ControlError> {
    tokio::pin!(stopped);
    let deadline = lease_deadline(claim.lease_expires_at);
    let pings: Option<WorkProgressPings> = work_progress(client, &claim, session_id);
    let republish = matches!(claim.request.work, LocationWork::Republish { .. });
    if republish && options.checkout.is_none() {
        return Ok(republish_turn(&claim, deadline, pings));
    }
    let mut files: Vec<PathBuf> = Vec::new();
    let outcome = if republish {
        LocationWorkOutcome::PublishFailed {
            generation: claim.generation,
            error: format!(
                "Target {} has artifact_store configured. Use `sqb publish`.",
                options.target
            ),
        }
    } else if generation == Some(claim.generation)
        && files_unchanged(&options.project_dir, watched, &[])
    {
        let mut shutting_down = false;
        let expires = async {
            tokio::select! {
                result = &mut stopped => { shutting_down = true; result },
                () = tokio::time::sleep_until(deadline) => Ok(()),
            }
        };
        let copy = ((client, session_id, claim.generation), pings.as_ref());
        let checked = perform_work(
            (options, script, (runtime, connected)),
            claim.request.work,
            copy,
            expires,
        )
        .await?;
        let Some((outcome, written, keep)) = checked else {
            drop(write_output(&[(
                Stream::Stderr,
                "Location work stopped before completion; no result reported.\n",
            )]));
            return Ok((!shutting_down).then_some(LocationWorkTurn {
                files,
                sync: false,
                claimed: true,
                republish: None,
            }));
        };
        files = written;
        if files_unchanged(&options.project_dir, watched, &files) {
            if let LocationWorkOutcome::Plan { document, diffs } = &outcome {
                keep_plan(keep, (document, diffs));
            }
            outcome
        } else {
            LocationWorkOutcome::Superseded {}
        }
    } else {
        LocationWorkOutcome::Superseded {}
    };
    let sync = matches!(outcome, LocationWorkOutcome::SyncStarted {});
    let result = LocationWorkResult {
        claim_id: claim.claim_id,
        session_id,
        outcome,
    };
    let Some(counted) = acknowledge_work(
        async || client.complete(claim.request.request_id, &result).await,
        (deadline, *refusals),
        stopped.as_mut(),
    )
    .await?
    else {
        return Ok(None);
    };
    *refusals = counted;
    Ok(Some(LocationWorkTurn {
        files,
        sync,
        claimed: true,
        republish: None,
    }))
}

/// Progress reports on a claimed plan or republish; `None` for other work or when they could not start.
fn work_progress(
    client: &LocationWorkClient,
    claim: &LocationWorkClaim,
    session_id: Uuid,
) -> Option<WorkProgressPings> {
    let step: &str = match &claim.request.work {
        LocationWork::Plan { .. } => READING_COPY_STEP,
        LocationWork::Republish { .. } => REPUBLISH_WAITING_STEP,
        _ => return None,
    };
    match start_work_progress(
        client,
        (claim.request.request_id, claim.claim_id, session_id),
        step,
    ) {
        Ok(pings) => Some(pings),
        Err(error) => {
            drop(write_output(&[(
                Stream::Stderr,
                &format!("Progress reports could not start: {error}\n"),
            )]));
            None
        }
    }
}

/// One named operation and a plan to keep once checked; `None` when it stopped at shutdown or its lease ended.
async fn perform_work(
    (options, script, (runtime, connected)): (
        &LocationServe,
        &Path,
        (&mpsc::Sender<LocationRuntimeRequest>, bool),
    ),
    work: LocationWork,
    copy: ((&LocationWorkClient, Uuid, i64), Option<&WorkProgressPings>),
    expires: impl Future<Output = Result<(), ControlError>>,
) -> Result<Option<(LocationWorkOutcome, Vec<PathBuf>, Option<PlanToKeep>)>, ControlError> {
    let message = match &work {
        LocationWork::CheckConnection {} => "Checking requested location connection...\n",
        LocationWork::SyncWarehouse {} => "Synchronizing warehouse history on request...\n",
        LocationWork::EvaluateSensor { .. } => "Running a sensor's function...\n",
        LocationWork::Plan { .. } => "Planning requested command...\n",
        LocationWork::Preview { .. } => "Previewing a model's rows on request...\n",
        LocationWork::Republish { .. } => "Republishing on request...\n",
    };
    drop(write_output(&[(Stream::Stderr, message)]));
    Ok(match work {
        LocationWork::Republish { .. } => None,
        LocationWork::SyncWarehouse {} => {
            Some((LocationWorkOutcome::SyncStarted {}, Vec::new(), None))
        }
        LocationWork::CheckConnection {} => {
            check_location_connection((options, script, connected), expires)
                .await?
                .map(|(healthy, _, files)| {
                    (LocationWorkOutcome::Connection { healthy }, files, None)
                })
        }
        LocationWork::Preview {
            model,
            limit,
            defer_to,
        } => run_location_preview(
            (options, script),
            (&model, limit, defer_to.as_deref()),
            expires,
        )
        .await?
        .map(|document| (LocationWorkOutcome::Preview { document }, Vec::new(), None)),
        LocationWork::EvaluateSensor { evaluation } => run_sensor_function(
            (options, script),
            (&*evaluation, evaluation.definition.timeout_seconds.get()),
            expires,
        )
        .await?
        .map(|outcome| {
            (
                LocationWorkOutcome::SensorEvaluation { outcome },
                Vec::new(),
                None,
            )
        }),
        LocationWork::Plan {
            selection,
            settings,
            fresh,
            jobs,
            given,
            members,
            previews,
            live,
            ..
        } => {
            let planned = plan_location(
                (options, runtime),
                (
                    ((&selection, &jobs), &members),
                    (&settings, &given),
                    (fresh, previews, live),
                ),
                copy,
                expires,
            )
            .await?;
            if copy.1.is_some_and(WorkProgressPings::fenced) {
                drop(write_output(&[(
                    Stream::Stderr,
                    "The server stopped waiting for this plan; its result will be discarded.\n",
                )]));
            }
            planned.map(|((document, diffs), keep)| {
                (
                    LocationWorkOutcome::Plan { document, diffs },
                    Vec::new(),
                    keep,
                )
            })
        }
    })
}

use dagnet_commands::location::main::{
    acknowledge_work::acknowledge_work, lease_deadline::lease_deadline,
};
use dagnet_commands::location::models::WorkRefusals;
