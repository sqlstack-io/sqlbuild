//! One privileged owner supervises both launchers; workers receive only claim-scoped HTTP.

use sqlbuild_core::process_environment::constants::PROJECT_STATE_DIR_VARIABLE;
use sqlbuild_core::process_environment::main::environment_without_env_file::environment_without_env_file;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::time::{Duration, Instant};

use chrono::{TimeDelta, Utc};
use sqlbuild_orchestration::credentials::main::tokens::issue_token::issue_token;
use sqlbuild_orchestration::credentials::models::{AuditContext, CredentialScope};
use sqlbuild_orchestration::runs::constants::UNREPORTED_END_KEYS;
use sqlbuild_orchestration::runs::main::execution::advance_groups::advance_groups;
use sqlbuild_orchestration::runs::main::execution::change_run::change_run;
use sqlbuild_orchestration::runs::main::execution::change_run_batch::change_run_batch;
use sqlbuild_orchestration::runs::main::execution::claim_next_run::claim_next_run;
use sqlbuild_orchestration::runs::main::execution::observe_run::observe_run;
use sqlbuild_orchestration::runs::models::{
    RunAuthority, RunChange, RunChangeRequest, RunClaim, RunDispatch, RunObservation, RunOutcome,
    RunReasonCode, RunStatus,
};
use sqlbuild_orchestration::scheduler::constants::RENEW_INTERVAL_SECONDS;
use sqlbuild_orchestration::scheduler::main::renew_lease::renew_lease;
use sqlbuild_orchestration::scheduler::models::{SchedulerCycle, SchedulerLease};
use sqlbuild_orchestration::snapshots::main::reads::current_snapshot_record::current_snapshot_record;
use sqlbuild_orchestration::store::errors::ControlError;
use sqlbuild_orchestration::store::models::ControlStore;
use sqlbuild_orchestration::worker::constants::{WORKER_SILENCE_LIMIT, WORKER_STOP_GRACE_SECONDS};
use sqlbuild_orchestration::worker::models::WorkerSignal;
use sqlbuild_process_ownership::ownership::main::{
    prepare_worker::prepare_worker, start_worker::start_worker,
};
use tokio::process::Command;
use uuid::Uuid;

use crate::dev_stop::main::stop_switch::stop_switch;
use crate::snapshot_files::main::snapshot_copy::snapshot_copy;
use crate::workers::_helpers::invocation::{arguments, environment, excluded};
use crate::workers::constants::SLOW_SCHEDULER_CYCLE;
use crate::workers::models::{
    ClaimedWorker, DockerWorker, LaunchFailure, Launcher, LocalLauncher, LocalSpawn, WorkerChild,
    WorkerExit, Workers,
};

impl sqlbuild_orchestration::scheduler::types::RunLauncher for Workers {
    async fn poll(
        &mut self,
        store: &ControlStore,
        lease: Option<&SchedulerLease>,
    ) -> Result<(), ControlError> {
        if let Some(lease) = lease {
            let eligible = self.configuration.dispatch_scopes();
            for location in self.configuration.locations() {
                self.entering("advancing job groups", Some(lease));
                let scope = location.scope();
                advance_groups(
                    store,
                    lease,
                    (
                        scope.pool_caps,
                        RunDispatch {
                            scope: Some((scope.location_id, scope.target)),
                            eligible: Some(&eligible),
                        },
                    ),
                )
                .await?;
            }
            self.recover(store, lease).await?;
            self.prune_snapshot_files(store, lease).await?;
        }
        let mut renewed = Instant::now();
        for index in (0..self.active.len()).rev() {
            self.entering("inspecting a worker", lease);
            if renewed.elapsed() >= Duration::from_secs(RENEW_INTERVAL_SECONDS)
                && let Some(lease) = lease
            {
                renew_lease(store, lease).await?;
                renewed = Instant::now();
            }
            let mut state = observe_run(store, self.active[index].claim.request.run_id).await?;
            if self.active[index].relaunch.is_some() {
                if let Some(lease) = lease
                    && self.relaunch((store, lease), index, &state).await?
                {
                    self.active.swap_remove(index);
                }
                continue;
            }
            let exit = match self.active[index].child.as_mut() {
                Some(child) => child.try_wait().await?,
                None => None,
            };
            if self.active[index].interrupted(exit, &state) {
                let Some(lease) = lease else {
                    self.active.swap_remove(index);
                    continue;
                };
                if self.resume_launch((store, lease), index).await? {
                    self.active.swap_remove(index);
                }
                continue;
            }
            let worker = &mut self.active[index];
            if worker.exit.is_none()
                && let Some(exit) = exit
            {
                drop(writeln!(
                    std::io::stderr().lock(),
                    "Worker for run {} {}",
                    worker.claim.request.run_id,
                    exited(exit)
                ));
            }
            worker.record_exit(exit);
            if worker.exit.is_none()
                && let Some(child) = worker.child.as_mut()
            {
                let now = state.observed_at;
                let not_started = matches!(state.status, RunStatus::Queued | RunStatus::Launched)
                    && worker.relaunched_at.map_or_else(
                        || {
                            state
                                .claimed_at
                                .max(state.launch_interrupted_at)
                                .is_some_and(|launched| now - launched > TimeDelta::minutes(2))
                        },
                        |launched| launched.elapsed() > Duration::from_secs(120),
                    );
                let silent = state.last_heartbeat_at.is_some_and(|last| {
                    (now - last)
                        .to_std()
                        .is_ok_and(|silent| silent > WORKER_SILENCE_LIMIT)
                }) && worker
                    .relaunched_at
                    .is_none_or(|launched| launched.elapsed() > WORKER_SILENCE_LIMIT);
                if (state.cancel_requested_at.is_some() || not_started || silent)
                    && worker.stopping.is_none()
                {
                    child.terminate().await?;
                    worker.stopping = Some(Instant::now());
                    record_signal(
                        (store, lease),
                        (&worker.claim, &state),
                        WorkerSignal::Terminate,
                    )
                    .await;
                }
                if state.force_cancel_requested
                    || worker.stopping.is_some_and(|at| {
                        at.elapsed() >= Duration::from_secs(u64::from(WORKER_STOP_GRACE_SECONDS))
                    })
                {
                    worker.forced |= state.force_cancel_requested;
                    child.kill().await?;
                    if !worker.killed {
                        worker.killed = true;
                        record_signal((store, lease), (&worker.claim, &state), WorkerSignal::Kill)
                            .await;
                    }
                    let exit = child.try_wait().await?;
                    worker.record_exit(exit);
                    state = observe_run(store, worker.claim.request.run_id).await?;
                }
            }
            if worker.exit.is_some() || worker.child.is_none() {
                if !terminal(state.status) {
                    let Some(lease) = lease else {
                        continue;
                    };
                    let outcome = if state.cancel_requested_at.is_some() {
                        RunOutcome::Cancelled
                    } else {
                        RunOutcome::Failed
                    };
                    worker.publish_launch_failure(store, lease).await?;
                    let lost = (worker.child.is_some() && outcome == RunOutcome::Failed)
                        .then_some((&state, worker.exit));
                    let reason: String = if worker.child.is_none() {
                        "worker launch preparation failed before a child started".into()
                    } else if worker.forced {
                        "the cancel was forced, so the worker was killed without waiting for it to stop".into()
                    } else if worker.recovered
                        && worker.stopping.is_none()
                        && state.cancel_requested_at.is_none()
                    {
                        "the control service restarted during this run, and its worker stopped without reporting a result".into()
                    } else {
                        unreported_exit(worker.exit)
                    };
                    publish_end(
                        (store, lease, &worker.claim),
                        lost,
                        (
                            UNREPORTED_END_KEYS[0],
                            RunChange::Finished {
                                outcome,
                                reason,
                                reason_code: Some(if outcome == RunOutcome::Cancelled {
                                    RunReasonCode::Cancelled
                                } else if worker.child.is_none() {
                                    RunReasonCode::LaunchFailed
                                } else {
                                    RunReasonCode::WorkerLost
                                }),
                                exit_code: worker.exit.and_then(WorkerExit::code),
                                help: None,
                            },
                        ),
                    )
                    .await?;
                }
                self.active.swap_remove(index);
            }
        }
        let Some(lease) = lease else {
            return Ok(());
        };
        self.launch_available(store, lease).await
    }

    /// Never release claims until children have physically stopped, even if shutdown loses its fence.
    async fn shutdown(
        &mut self,
        store: &ControlStore,
        lease: Option<&SchedulerLease>,
    ) -> Result<(), ControlError> {
        self.shutdown_workers(store, lease).await
    }

    fn cycled(&mut self, cycle: &SchedulerCycle) {
        let timings = &cycle.timings;
        if timings.total() >= SLOW_SCHEDULER_CYCLE {
            drop(writeln!(
                std::io::stderr().lock(),
                "Slow scheduler cycle: {} ms (lease {} ms, triggers {} ms, run monitor {} ms, tick cleanup {} ms, next due {} ms)",
                timings.total().as_millis(),
                timings.lease.as_millis(),
                timings.triggers.as_millis(),
                timings.monitor.as_millis(),
                timings.prune.as_millis(),
                timings.next_due.as_millis(),
            ));
        }
    }

    /// A claim whose commit outcome is unknown is adopted by the next recovery pass.
    fn retrying(&mut self, error: &ControlError) {
        let subject = match error {
            ControlError::Launcher(_) => "Worker launcher unavailable",
            ControlError::Fenced(_) => "Scheduler fenced",
            _ => "Control store unavailable",
        };
        if !matches!(error, ControlError::Launcher(_)) {
            self.recovered_epoch = None;
        }
        drop(writeln!(
            std::io::stderr().lock(),
            "{subject}; the scheduler retries: {error}"
        ));
    }
}

impl Workers {
    /// Whether workers start through the Docker or Podman API, whose health the server reports.
    pub(crate) fn uses_container_api(&self) -> bool {
        !self.configuration.docker.is_empty()
    }
}

impl Workers {
    async fn launch_available(
        &mut self,
        store: &ControlStore,
        lease: &SchedulerLease,
    ) -> Result<(), ControlError> {
        let mut renewed = Instant::now();
        let eligible = self.configuration.dispatch_scopes();
        for location in self.configuration.locations() {
            let scope = location.scope();
            let running = self
                .active
                .iter()
                .filter(|worker| {
                    worker.claim.request.location_id == scope.location_id
                        && worker.claim.request.target == scope.target
                })
                .count();
            if running < scope.max_workers.get()
                && let Launcher::Docker(docker) = location
            {
                docker.reachable().await?;
            }
            for _ in running..scope.max_workers.get() {
                sqlbuild_orchestration::scheduler::types::RunLauncher::entering(
                    self,
                    "dispatching a worker",
                    Some(lease),
                );
                if renewed.elapsed() >= Duration::from_secs(RENEW_INTERVAL_SECONDS) {
                    renew_lease(store, lease).await?;
                    renewed = Instant::now();
                }
                let Some(claim) = claim_next_run(
                    store,
                    lease,
                    scope.pool_caps,
                    RunDispatch {
                        scope: Some((scope.location_id, scope.target)),
                        eligible: Some(&eligible),
                    },
                )
                .await?
                else {
                    break;
                };
                drop(writeln!(
                    std::io::stderr().lock(),
                    "Run {} claimed",
                    claim.request.run_id
                ));
                let index = self.active.len();
                self.active.push(ClaimedWorker {
                    claim,
                    child: None,
                    stopping: None,
                    exit: None,
                    launch_failure: None,
                    recovered: false,
                    forced: false,
                    killed: false,
                    group: None,
                    relaunch: None,
                    relaunched_at: None,
                });
                let worker = &mut self.active[index];
                let claim = &worker.claim;
                if matches!(location, Launcher::Local(_)) && claim.request.image_id.is_some() {
                    worker.launch_failure = Some("local_image_rejected");
                    worker.publish_launch_failure(store, lease).await?;
                    let claim = &worker.claim;
                    publish(store, lease, claim, ("local-image-rejected", RunChange::Finished { outcome: RunOutcome::Failed, reason: "image-pinned runs require a Docker launcher, not a local interpreter".into(), reason_code: Some(RunReasonCode::LaunchRejected), exit_code: None, help: None })).await?;
                    self.active.swap_remove(index);
                    continue;
                }
                let container_id = if let Launcher::Docker(location) = location {
                    match DockerWorker::prepare(location, claim) {
                        Ok(child) => {
                            let name = child.name.clone();
                            worker.child = Some(WorkerChild::Docker(child));
                            Some(name)
                        }
                        Err(_) => {
                            worker.launch_failure = Some("docker_configuration_rejected");
                            worker.publish_launch_failure(store, lease).await?;
                            let claim = &worker.claim;
                            publish(store, lease, claim, ("docker-image-rejected", RunChange::Finished {
                                outcome: RunOutcome::Failed, reason: "Docker worker requires a pinned image and supported launcher configuration".into(), reason_code: Some(RunReasonCode::LaunchRejected), exit_code: None,
                                help: None,
                            })).await?;
                            self.active.swap_remove(index);
                            continue;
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
                    Launcher::Local(location) => {
                        match started_copy(store, location, claim).await.and_then(|copy| {
                            prepare_spawn(
                                (location, copy.as_deref()),
                                claim,
                                &credential.bearer,
                                &self.control_variable,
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
                    Launcher::Docker(_) => None,
                };
                drop(writeln!(
                    std::io::stderr().lock(),
                    "Worker launch for run {} starting",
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
                        worker.child = Some(WorkerChild::Local(child));
                    }),
                    None => {
                        if let (Launcher::Docker(location), Some(WorkerChild::Docker(child))) =
                            (location, &worker.child)
                            && let Err(failure) = child
                                .launch(
                                    (store, location),
                                    claim,
                                    &credential.bearer,
                                    &self.control_variable,
                                )
                                .await
                        {
                            match failure {
                                LaunchFailure::Unavailable(reason) => {
                                    if worker
                                        .wait_to_launch(
                                            (store, lease),
                                            &location.launch_retry,
                                            (&credential.bearer, reason),
                                        )
                                        .await?
                                    {
                                        self.active.swap_remove(index);
                                    }
                                    break;
                                }
                                LaunchFailure::Failed(error) => {
                                    worker.record_exit(Some(WorkerExit::Absent));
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
                            "Worker launched for run {}",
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
                                    reason: "local worker process could not start".into(),
                                    reason_code: Some(RunReasonCode::LaunchFailed),
                                    exit_code: None,
                                    help: None,
                                },
                            ),
                        )
                        .await?;
                        self.active.swap_remove(index);
                    }
                }
            }
        }
        Ok(())
    }
}

/// The worker holds its claim's ownership before it runs any code; other platforms never adopt. It leads its own process group, so a terminal's Ctrl+C reaches the server, not the worker, and stopping the worker stops everything it started.
fn prepare_spawn(
    (location, copy): (&LocalLauncher, Option<&Path>),
    claim: &RunClaim,
    bearer: &str,
    control_variable: &str,
) -> Result<LocalSpawn, ControlError> {
    let mut command = std::process::Command::new(&location.executable);
    command
        .args(arguments(&Launcher::Local(location).scope(), claim))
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
        .envs(copy.map(|_| (PROJECT_STATE_DIR_VARIABLE, &location.project_dir)))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let (command, ownership) = prepare_worker(command, &location.claim(claim))?;
    let mut command = Command::from(command);
    command.kill_on_drop(true);
    Ok(LocalSpawn { command, ownership })
}

/// The copy of the claim's snapshot when the location has published a newer one since, or none to start from the project itself.
async fn started_copy(
    store: &ControlStore,
    location: &LocalLauncher,
    claim: &RunClaim,
) -> Result<Option<PathBuf>, ControlError> {
    let request = &claim.request;
    let current = current_snapshot_record(store, request.location_id, &request.target).await?;
    if current.is_none_or(|current| current.snapshot_id == request.snapshot_id) {
        return Ok(None);
    }
    Ok(snapshot_copy(
        &location.project_dir,
        (request.location_id, request.snapshot_id),
    ))
}

impl LocalLauncher {
    pub(in crate::workers) fn claim<'a>(
        &'a self,
        claim: &RunClaim,
    ) -> sqlbuild_process_ownership::ownership::models::Claim<'a> {
        sqlbuild_process_ownership::ownership::models::Claim {
            project_dir: &self.project_dir,
            location_id: self.location_id,
            claim_id: claim.claim_id,
        }
    }
}

impl LocalSpawn {
    /// A child whose ownership could not be completed is killed before the error is returned.
    fn spawn(mut self) -> Result<tokio::process::Child, ControlError> {
        let mut child = self.command.spawn()?;
        if let Err(error) = child
            .id()
            .ok_or_else(|| std::io::Error::other("worker exited before it was owned"))
            .and_then(|id| start_worker(self.ownership, id))
        {
            drop(child.start_kill());
            return Err(error.into());
        }
        Ok(child)
    }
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
    /// Record the worker's exit once it is seen; its process group may be reused from then on, so a forced stop, even one that retries shutdown while the store is away, must no longer signal it.
    pub(in crate::workers) fn record_exit(&mut self, exit: Option<WorkerExit>) {
        self.exit = self.exit.or(exit);
        if self.exit.is_some()
            && let Some(group) = self.group.take()
        {
            stop_switch().forget_group(group);
        }
    }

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
    change_run(store, RunAuthority::Scheduler(lease), &request).await?;
    log_end(&request);
    Ok(())
}

/// Record that the run's worker was sent `signal`, while the run is active and this server holds the lease; a failure to record it only logs, so supervision carries on.
async fn record_signal(
    (store, lease): (&ControlStore, Option<&SchedulerLease>),
    (claim, state): (&RunClaim, &RunObservation),
    signal: WorkerSignal,
) {
    let Some(lease) = lease.filter(|_| !terminal(state.status)) else {
        return;
    };
    let at = Utc::now();
    let event = format!("worker-signalled-{signal:?}-{}", at.timestamp_micros());
    let change = RunChange::WorkerSignalled {
        signal,
        at,
        grace_seconds: WORKER_STOP_GRACE_SECONDS,
    };
    if let Err(error) = publish(store, lease, claim, (&event, change)).await {
        drop(writeln!(
            std::io::stderr().lock(),
            "Could not record stopping the worker of run {}: {error}",
            claim.request.run_id
        ));
    }
}

/// End the run with `finished`. When `lost` says its worker stopped while the run was going, first fail the nodes it was still building with the lost-worker code, naming it and its last heartbeat, in the same transaction, so a restart never finds one without the other; a worker that never started the run was building none.
pub(in crate::workers) async fn publish_end(
    (store, lease, claim): (&ControlStore, &SchedulerLease, &RunClaim),
    lost: Option<(&RunObservation, Option<WorkerExit>)>,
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
                exit_code: exit.and_then(WorkerExit::code),
            },
        ));
    }
    requests.push(request(event, finished));
    change_run_batch(store, (RunAuthority::Scheduler(lease), &requests), None).await?;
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

/// How a worker's exit reads in the server log, after "Worker for run <id>".
fn exited(exit: WorkerExit) -> String {
    match exit {
        WorkerExit::Code(code) => format!("exited with code {code}"),
        WorkerExit::Absent => {
            "is gone: its container or process no longer exists, or its container never started"
                .into()
        }
    }
}

/// Why a worker's run ended when the worker stopped without reporting its result.
pub(in crate::workers) fn unreported_exit(exit: Option<WorkerExit>) -> String {
    match exit {
        Some(WorkerExit::Code(code)) => {
            format!("the worker exited with code {code} without reporting a result")
        }
        _ => "the worker stopped without reporting a result".into(),
    }
}

pub(in crate::workers) fn terminal(status: RunStatus) -> bool {
    !matches!(
        status,
        RunStatus::Queued | RunStatus::Launched | RunStatus::Running | RunStatus::Unresponsive
    )
}

pub(in crate::workers) fn exit_code(exit: ExitStatus) -> i64 {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        i64::from(
            exit.code()
                .unwrap_or_else(|| 128 + exit.signal().unwrap_or(0)),
        )
    }
    #[cfg(not(unix))]
    i64::from(exit.code().unwrap_or(1))
}
