//! One privileged owner supervises both launchers; workers receive only claim-scoped HTTP.

use sqlbuild_core::process_environment::constants::PROJECT_STATE_DIR_VARIABLE;
use sqlbuild_core::process_environment::main::environment_without_env_file::environment_without_env_file;
use sqlbuild_orchestration::runs::models::SqlRunHost;
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::{TimeDelta, Utc};
use dagnet_auth::credentials::main::tokens::issue_token::issue_token;
use dagnet_auth::credentials::models::{AuditContext, CredentialScope};
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_server::groups::models::RunStatus;
use dagnet_server::run_process::constants::STOP_WAIT;
use dagnet_server::run_process::models::RunObservation;
use dagnet_server::run_process::models::RunProcessSignal;
use dagnet_server::runs::main::execution::change_run::change_run;
use dagnet_server::runs::main::execution::change_run_batch::change_run_batch;
use dagnet_server::runs::models::RunAuthority;
use dagnet_server::runs::models::RunOutcome;
use dagnet_server::runs::models::RunReasonCode;
use dagnet_server::snapshots::main::current_snapshot_record::current_snapshot_record;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use sqlbuild_orchestration::runs::models::{RunChange, RunChangeRequest, RunClaim};
use uuid::Uuid;

use crate::dev_stop::main::stop_switch::stop_switch;
use crate::snapshot_files::constants::SNAPSHOT_FILES_DIRECTORY;
use crate::workers::_helpers::invocation::{arguments, environment, excluded};
use crate::workers::constants::WORKER_NAMES;
use crate::workers::models::ClaimedWorker;
use dagnet_cli::run_processes::models::RunProcessExit;
use dagnet_cli::snapshot_files::main::snapshot_copy::snapshot_copy;
use dagnet_server::sandbox_workers::models::{
    LaunchFailure, LaunchResult, LocalSandboxWorker, LocalSpawn, RunProcessChild, SandboxWorker,
};

impl ClaimedWorker {
    pub(super) async fn start(
        &mut self,
        (store, lease): (&ControlStore, &SchedulerLease),
        (location, control_variable): (SandboxWorker<'_>, &str),
    ) -> Result<LaunchResult, ControlError> {
        let worker = self;
        let claim = &worker.claim;
        if matches!(location, SandboxWorker::Local(_)) && claim.request.image_id.is_some() {
            worker.launch_failure = Some("local_image_rejected");
            worker.publish_launch_failure(store, lease).await?;
            let claim = &worker.claim;
            publish(
                store,
                lease,
                claim,
                (
                    "local-image-rejected",
                    RunChange::Finished {
                        outcome: RunOutcome::Failed,
                        reason:
                            "image-pinned runs require a Docker launcher, not a local interpreter"
                                .into(),
                        reason_code: Some(RunReasonCode::LaunchRejected),
                        exit_code: None,
                        help: None,
                    },
                ),
            )
            .await?;
            return Ok(LaunchResult::Rejected);
        }
        let container_id = if let SandboxWorker::Docker(location) = location {
            match crate::workers::_helpers::docker::prepare(location, claim) {
                Ok(child) => {
                    let name = child.name.clone();
                    worker.child = Some(RunProcessChild::Docker(child));
                    Some(name)
                }
                Err(_) => {
                    worker.launch_failure = Some("docker_configuration_rejected");
                    worker.publish_launch_failure(store, lease).await?;
                    let claim = &worker.claim;
                    publish(store, lease, claim, ("docker-image-rejected", RunChange::Finished {
                                outcome: RunOutcome::Failed, reason: "Docker run process requires a pinned image and supported sandbox worker configuration".into(), reason_code: Some(RunReasonCode::LaunchRejected), exit_code: None,
                                help: None,
                            })).await?;
                    return Ok(LaunchResult::Rejected);
                }
            }
        } else {
            None
        };
        let context = AuditContext {
            actor: format!("scheduler/{}", lease.holder),
            granting_role: "scheduler".into(),
            request_id: claim.claim_id,
            ip_address: None,
        };
        let credential = issue_token(
            store,
            &context,
            CredentialScope::Run {
                run_id: claim.request.run_id,
                claim_id: claim.claim_id,
            },
            Utc::now() + TimeDelta::days(7),
        )
        .await?;
        let local_command = match location {
            SandboxWorker::Local(location) => {
                match started_copy(store, location, claim)
                    .await
                    .and_then(|(copy, checkout)| {
                        prepare_spawn(
                            (location, copy.as_deref(), checkout),
                            claim,
                            &credential.bearer,
                            control_variable,
                        )
                    }) {
                    Ok(command) => Some(command),
                    Err(error) => {
                        worker.launch_failure = Some("local_preparation_failed");
                        worker.publish_launch_failure(store, lease).await?;
                        return Err(error);
                    }
                }
            }
            SandboxWorker::Docker(_) => None,
        };
        drop(writeln!(
            std::io::stderr().lock(),
            "Run process launch for run {} starting",
            claim.request.run_id
        ));
        publish(
            store,
            lease,
            claim,
            ("local-launched", RunChange::Launched { container_id }),
        )
        .await?;
        let launched = match local_command {
            Some(command) => command.spawn().map(|child| {
                worker.group = child.id();
                if let Some(group) = worker.group {
                    stop_switch().register_group(group);
                }
                worker.child = Some(RunProcessChild::Local(child));
            }),
            None => {
                if let (SandboxWorker::Docker(location), Some(RunProcessChild::Docker(child))) =
                    (location, &worker.child)
                    && let Err(failure) = crate::workers::_helpers::docker::launch(
                        child,
                        (store, location),
                        (claim, &credential.bearer),
                        control_variable,
                    )
                    .await
                {
                    match failure {
                        LaunchFailure::Unavailable(reason) => {
                            let ended = worker
                                .wait_to_launch(
                                    (store, lease),
                                    &location.launch_retry,
                                    (&credential.bearer, reason),
                                )
                                .await?;
                            return Ok(LaunchResult::Unavailable { ended });
                        }
                        LaunchFailure::Failed(error) => {
                            worker.record_exit(Some(RunProcessExit::Absent));
                            worker.launch_refusal = Some(error.to_string());
                            worker.launch_failure = Some("docker_launch_failed");
                            worker.publish_launch_failure(store, lease).await?;
                            return Err(error);
                        }
                    }
                }
                Ok(())
            }
        };
        match launched {
            Ok(()) => {
                drop(writeln!(
                    std::io::stderr().lock(),
                    "Run process launched for run {}",
                    claim.request.run_id
                ));
            }
            Err(_) => {
                worker.launch_failure = Some("local_spawn_failed");
                worker.publish_launch_failure(store, lease).await?;
                let claim = &worker.claim;
                publish(
                    store,
                    lease,
                    claim,
                    (
                        "local-spawn-failed",
                        RunChange::Finished {
                            outcome: RunOutcome::Failed,
                            reason: "local run process could not start".into(),
                            reason_code: Some(RunReasonCode::LaunchFailed),
                            exit_code: None,
                            help: None,
                        },
                    ),
                )
                .await?;
                return Ok(LaunchResult::Rejected);
            }
        }
        Ok(LaunchResult::Started)
    }
}
/// The worker holds its claim's ownership before it runs any code; other platforms never adopt. It leads its own process group, so a terminal's Ctrl+C reaches the server, not the worker, and stopping the worker stops everything it started.
fn prepare_spawn(
    (location, copy, checkout): (
        &LocalSandboxWorker,
        Option<&Path>,
        Option<(&'static str, String)>,
    ),
    claim: &RunClaim,
    bearer: &str,
    control_variable: &str,
) -> Result<LocalSpawn, ControlError> {
    let mut command = std::process::Command::new(&location.executable);
    command
        .args(arguments(&SandboxWorker::Local(location).scope(), claim))
        .arg(copy.unwrap_or(&location.project_dir))
        .current_dir(&location.project_dir)
        .env_clear()
        .envs(
            environment_without_env_file()
                .into_iter()
                .filter(|(key, _)| {
                    key.to_str()
                        .is_none_or(|key| !excluded(key, control_variable))
                }),
        )
        .envs(environment(claim, bearer))
        .envs(location.written.iter().cloned())
        .env_remove(crate::launcher::constants::WORKER_CHECKOUT)
        .envs(checkout)
        .envs(copy.map(|_| (PROJECT_STATE_DIR_VARIABLE, &location.project_dir)));
    LocalSpawn::prepare(command, &location.claim(claim.claim_id, WORKER_NAMES))
}

/// An upload always uses its verified checkout, even when it is still current.
async fn started_copy(
    store: &ControlStore,
    location: &LocalSandboxWorker,
    claim: &RunClaim,
) -> Result<(Option<PathBuf>, Option<(&'static str, String)>), ControlError> {
    let request = &claim.request;
    if let Some(checkout) = super::invocation::checkout_environment(store, claim).await? {
        return Ok((None, Some(checkout)));
    }
    let current = current_snapshot_record(store, request.location_id, &request.target).await?;
    if current.is_none_or(|current| current.snapshot_id == request.snapshot_id) {
        return Ok((None, None));
    }
    Ok((
        snapshot_copy(
            &location.project_dir.join(SNAPSHOT_FILES_DIRECTORY),
            (request.location_id, request.snapshot_id),
        ),
        None,
    ))
}

impl Drop for ClaimedWorker {
    /// A worker dropped before its exit was seen no longer belongs to this scheduler's stop.
    fn drop(&mut self) {
        if let Some(group) = self.group.take() {
            stop_switch().forget_group(group);
        }
    }
}

impl ClaimedWorker {
    pub(in crate::workers) async fn publish_launch_failure(
        &mut self,
        store: &ControlStore,
        lease: &SchedulerLease,
    ) -> Result<(), ControlError> {
        if let Some(code) = self.launch_failure {
            publish(
                store,
                lease,
                &self.claim,
                (code, RunChange::LaunchFailed { code: code.into() }),
            )
            .await?;
            self.launch_failure = None;
        }
        Ok(())
    }
}

/// Publish `change` for `claim` under `lease`. The run change is boxed so each of the launch path's many publish calls holds a pointer, not a run change's whole state, on a debug build's stack.
pub(in crate::workers) async fn publish(
    store: &ControlStore,
    lease: &SchedulerLease,
    claim: &RunClaim,
    (event, change): (&str, RunChange),
) -> Result<(), ControlError> {
    let request = RunChangeRequest {
        event_id: Uuid::new_v5(&claim.claim_id, event.as_bytes()),
        run_id: claim.request.run_id,
        claim_id: Some(claim.claim_id),
        change,
    };
    Box::pin(change_run::<SqlRunHost>(
        store,
        RunAuthority::Scheduler(lease),
        &request,
    ))
    .await?;
    log_end(&request);
    Ok(())
}

/// Record that the run's worker was sent `signal`, while the run is active and this server holds the lease; a failure to record it only logs, so supervision carries on.
pub(super) async fn record_signal(
    (store, lease): (&ControlStore, Option<&SchedulerLease>),
    (claim, state): (&RunClaim, &RunObservation),
    signal: RunProcessSignal,
) {
    let Some(lease) = lease.filter(|_| !state.status.is_terminal()) else {
        return;
    };
    let at = Utc::now();
    let event = format!("worker-signalled-{signal:?}-{}", at.timestamp_micros());
    let change = RunChange::WorkerSignalled {
        signal,
        at,
        grace_seconds: u32::try_from(STOP_WAIT.as_secs()).unwrap_or(u32::MAX),
    };
    if let Err(error) = publish(store, lease, claim, (&event, change)).await {
        drop(writeln!(
            std::io::stderr().lock(),
            "Could not record stopping the run process of run {}: {error}",
            claim.request.run_id
        ));
    }
}

/// End the run with `finished`. When `lost` says its worker stopped while the run was going, first fail the nodes it was still building with the lost-worker code, naming it and its last heartbeat, in the same transaction, so a restart never finds one without the other; a worker that never started the run was building none.
pub(in crate::workers) async fn publish_end(
    (store, lease, claim): (&ControlStore, &SchedulerLease, &RunClaim),
    lost: Option<(&RunObservation, Option<RunProcessExit>)>,
    (event, finished): (&str, RunChange),
) -> Result<(), ControlError> {
    let request = |event: &str, change: RunChange| RunChangeRequest {
        event_id: Uuid::new_v5(&claim.claim_id, event.as_bytes()),
        run_id: claim.request.run_id,
        claim_id: Some(claim.claim_id),
        change,
    };
    let mut requests: Vec<RunChangeRequest> = Vec::with_capacity(2);
    if let Some((state, exit)) = lost
        .filter(|(state, _)| matches!(state.status, RunStatus::Running | RunStatus::Unresponsive))
    {
        requests.push(request(
            "local-worker-lost",
            RunChange::WorkerLost {
                worker_id: claim.claim_id,
                last_heartbeat_at: state.last_heartbeat_at,
                exit_code: exit.and_then(RunProcessExit::code),
            },
        ));
    }
    requests.push(request(event, finished));
    change_run_batch::<SqlRunHost>(store, (RunAuthority::Scheduler(lease), &requests), None)
        .await?;
    requests.iter().for_each(log_end);
    Ok(())
}

/// The server log line for a run the scheduler ended, naming the run, its outcome and why; other changes log nothing.
fn log_end(request: &RunChangeRequest) {
    if let RunChange::Finished {
        outcome,
        reason,
        reason_code,
        ..
    } = &request.change
    {
        drop(writeln!(
            std::io::stderr().lock(),
            "Run {} ended {}{}: {reason}",
            request.run_id,
            outcome.as_str(),
            reason_code
                .and_then(|code| serde_json::to_value(code).ok())
                .and_then(|code| code.as_str().map(|code| format!(" ({code})")))
                .unwrap_or_default(),
        ));
    }
}
use dagnet_server::sandbox_workers::types::SupervisedRunProcess;
