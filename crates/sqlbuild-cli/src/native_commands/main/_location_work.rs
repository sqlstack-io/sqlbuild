//! Named outbound work shares the watcher's generation boundary, never its interpreter.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::Utc;
use sqlbuild_orchestration::api::errors::ClientError;
use sqlbuild_orchestration::platform::main::work::start_work_progress::start_work_progress;
use sqlbuild_orchestration::platform::models::{
    LocationWork, LocationWorkClaim, LocationWorkClient, LocationWorkOutcome, LocationWorkPoll,
    LocationWorkResult, WorkProgressPings,
};
use sqlbuild_orchestration::store::errors::ControlError;
use tokio::sync::mpsc;
use tokio::time::Instant;
use uuid::Uuid;

use crate::argv::models::Stream;
use crate::native_commands::_helpers::command::paths::location_files;
use crate::native_commands::_helpers::command::terminal::write_output;
use crate::native_commands::_helpers::location::execution::check_location_connection;
use crate::native_commands::_helpers::location::plan_reuse::keep_plan;
use crate::native_commands::_helpers::location::republish::republish_turn;
use crate::native_commands::_helpers::location::sensor_function::run_sensor_function;
use crate::native_commands::_helpers::location::work::work_error;
use crate::native_commands::constants::{READING_COPY_STEP, REPUBLISH_WAITING_STEP};
use crate::native_commands::main::_location_group_plan::plan_members;
use crate::native_commands::main::_location_plan::plan_location;
use crate::native_commands::models::{
    LocationRuntimeRequest, LocationServe, LocationWatch, LocationWorkTurn, PlanToKeep,
};

/// Retry the exact completed result without rerunning it; a turn's `sync` asks the metadata loop to sync.
pub(super) async fn run_location_work(
    (options, script, (runtime, connected)): (
        &LocationServe,
        &Path,
        (&mpsc::Sender<LocationRuntimeRequest>, bool),
    ),
    (client, poll, watch): (&LocationWorkClient, &LocationWorkPoll, &LocationWatch),
    generation: Option<i64>,
    stopped: impl Future<Output = Result<(), ControlError>>,
) -> Result<Option<LocationWorkTurn>, ControlError> {
    tokio::pin!(stopped);
    let claim = tokio::select! {
        result = &mut stopped => { result?; return Ok(None); },
        result = client.poll(poll) => match result {
            Ok(Some(claim)) => claim,
            Ok(None) => return Ok(Some(LocationWorkTurn::default())),
            Err(error) => {
                work_error(&error)?;
                return Ok(Some(LocationWorkTurn::default()));
            },
        },
    };
    let deadline = Instant::now()
        + (claim.lease_expires_at - Utc::now())
            .to_std()
            .unwrap_or_default();
    let pings: Option<WorkProgressPings> = work_progress(client, &claim, poll.session_id);
    if matches!(claim.request.work, LocationWork::Republish { .. }) {
        return Ok(republish_turn(&claim, deadline, pings));
    }
    let mut files: Vec<PathBuf> = Vec::new();
    let outcome = if generation == Some(claim.generation)
        && location_files(
            &options.project_dir,
            &watch.rules,
            (&watch.local_files, &watch.output_folders),
        ) == watch.observed.0
    {
        let mut shutting_down = false;
        let expires = async {
            tokio::select! {
                result = &mut stopped => { shutting_down = true; result },
                () = tokio::time::sleep_until(deadline) => Ok(()),
            }
        };
        let copy = ((client, poll.session_id, claim.generation), pings.as_ref());
        let checked = perform_work(
            (options, script, (runtime, connected)),
            claim.request.work,
            copy,
            expires,
        )
        .await?;
        let Some((outcome, local_files, keep)) = checked else {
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
        files = local_files;
        let mut expected = watch.observed.clone();
        expected
            .0
            .retain(|stamp| !files.contains(&options.project_dir.join(&stamp.relative_path)));
        let mut excluded = watch.local_files.clone();
        excluded.extend(files.clone());
        if location_files(
            &options.project_dir,
            &watch.rules,
            (&excluded, &watch.output_folders),
        ) == expected.0
        {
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
        session_id: poll.session_id,
        outcome,
    };
    while Instant::now() < deadline {
        let completed = tokio::select! {
            result = &mut stopped => { result?; return Ok(None); },
            () = tokio::time::sleep_until(deadline) => break,
            result = client.complete(claim.request.request_id, &result) => result,
        };
        match completed {
            Ok(_) => {
                drop(write_output(&[(
                    Stream::Stderr,
                    "Location work completed.\n",
                )]));
                return Ok(Some(LocationWorkTurn {
                    files,
                    sync,
                    claimed: true,
                    republish: None,
                }));
            }
            Err(error) => {
                work_error(&error)?;
                if matches!(error, ClientError::Rejected(status) if status.is_client_error()) {
                    break;
                }
            }
        }
        tokio::select! {
            result = &mut stopped => { result?; return Ok(None); },
            () = tokio::time::sleep(Duration::from_secs(1)) => {},
        }
    }
    drop(write_output(&[(
        Stream::Stderr,
        "Location work acknowledgement expired; check the server result before retrying.\n",
    )]));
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
            ..
        } => {
            let planned = if members.is_empty() {
                plan_location(
                    (options, runtime),
                    ((&selection, &jobs), (&settings, &given), fresh),
                    copy,
                    expires,
                )
                .await?
            } else {
                plan_members(
                    (options, runtime),
                    (&members, (&settings, &given), fresh),
                    copy,
                    expires,
                )
                .await?
            };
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
