//! A run whose container API didn't answer, or whose launch was interrupted before its container started, keeps its claim and launches again, until its launcher's retry limits or the interrupted-launch limit end it.

use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::io::Write;
use std::time::{Duration, Instant};

use chrono::{TimeDelta, Utc};
use sqlbuild_orchestration::credentials::main::tokens::reissue_run_token::reissue_run_token;
use sqlbuild_orchestration::credentials::models::AuditContext;
use sqlbuild_orchestration::runs::main::execution::change_run::change_run;
use sqlbuild_orchestration::runs::main::execution::observe_run::observe_run;
use sqlbuild_orchestration::runs::models::{
    RunAuthority, RunChange, RunChangeRequest, RunOutcome, RunReasonCode, RunStatus,
};
use sqlbuild_orchestration::scheduler::models::SchedulerLease;
use sqlbuild_orchestration::store::errors::ControlError;
use sqlbuild_orchestration::store::models::ControlStore;
use sqlbuild_orchestration::worker::models::RunObservation;
use uuid::Uuid;

use crate::workers::_helpers::supervisor::{publish, publish_end};
use crate::workers::constants::INTERRUPTED_LAUNCH_LIMIT;
use crate::workers::models::{
    ClaimedWorker, LaunchFailure, LaunchRetry, Relaunch, WorkerChild, WorkerExit, Workers,
};

impl ClaimedWorker {
    /// After a launch the container API didn't answer: wait out the next back-off and record it, or end the run once `retry` allows no more attempts; whether the run ended. A start whose answer was lost may have started the container anyway, so a run past launching, even one that passed it between the check and a record such a run refuses, goes to monitoring, and an ending run's container is stopped before its claims are released, or, when the container API can't stop it, goes to monitoring, which retries the stop until it is seen stopped.
    pub(in crate::workers) async fn wait_to_launch(
        &mut self,
        (store, lease): (&ControlStore, &SchedulerLease),
        retry: &LaunchRetry,
        (bearer, reason): (&str, String),
    ) -> Result<bool, ControlError> {
        let run_id = self.claim.request.run_id;
        if past_launch(observe_run(store, run_id).await?.status) {
            self.hand_over();
            return Ok(false);
        }
        let now = Instant::now();
        let relaunch = self.relaunch.get_or_insert_with(|| Relaunch {
            launch: 1,
            failed_attempts: 0,
            first_failed: now,
            next_at: now,
            bearer: bearer.to_owned(),
            reason: String::new(),
        });
        relaunch.failed_attempts += 1;
        relaunch.reason = reason;
        let wait = retry.wait(relaunch.failed_attempts);
        let failed_attempts = relaunch.failed_attempts;
        let event: String = match relaunch.launch {
            1 => format!("launch-retrying-{failed_attempts}"),
            launch => format!("launch-{launch}-retrying-{failed_attempts}"),
        };
        let exhausted = failed_attempts >= retry.max_attempts
            || (relaunch.first_failed.elapsed() + wait).as_secs_f64() > retry.max_elapsed_seconds;
        if exhausted {
            let reason = format!(
                "the container API didn't answer {failed_attempts} launch attempts, so the worker never started: {}",
                relaunch.reason
            );
            let unconfirmed: bool = match self.child.as_mut() {
                Some(child) => matches!(child.kill().await, Err(ControlError::Launcher(_))),
                None => false,
            };
            if let Err(error) = publish_end(
                (store, lease, &self.claim),
                None,
                (
                    "launcher-unavailable",
                    RunChange::Finished {
                        outcome: RunOutcome::Failed,
                        reason,
                        reason_code: Some(RunReasonCode::LauncherUnavailable),
                        exit_code: None,
                        help: None,
                    },
                ),
            )
            .await
            {
                if !refused_as(store, run_id, &error, past_launch).await? {
                    return Err(error);
                }
                self.hand_over();
                return Ok(false);
            }
            drop(writeln!(
                std::io::stderr().lock(),
                "Worker launch for run {run_id} failed: the container API didn't answer {failed_attempts} attempts"
            ));
            if unconfirmed {
                self.stopping = Some((Instant::now(), "the launcher could not confirm startup"));
                self.hand_over();
                return Ok(false);
            }
            self.relaunch = None;
            return Ok(true);
        }
        relaunch.next_at = now + wait;
        let change = RunChange::LaunchRetrying {
            attempt: failed_attempts + 1,
            max_attempts: retry.max_attempts,
            reason: relaunch.reason.clone(),
        };
        drop(writeln!(
            std::io::stderr().lock(),
            "Worker launch for run {run_id} waiting: the container API is unavailable ({}); launch attempt {}/{} in {:.1} s",
            relaunch.reason,
            failed_attempts + 1,
            retry.max_attempts,
            wait.as_secs_f64()
        ));
        if let Err(error) = publish(store, lease, &self.claim, (&event, change)).await {
            if !refused_as(store, run_id, &error, past_launch).await? {
                return Err(error);
            }
            self.hand_over();
        }
        Ok(false)
    }

    /// The container started despite a launch answer that was lost: normal monitoring owns the worker from now, so a cancel stops it and its exit ends the run.
    fn hand_over(&mut self) {
        self.relaunch = None;
        self.relaunched_at = Some(Instant::now());
    }
}

/// Whether the store refused a change to run `run_id` because the run moved on meanwhile, as `moved_on` judges its status now: a worker that started or finished while the scheduler decided.
async fn refused_as(
    store: &ControlStore,
    run_id: Uuid,
    error: &ControlError,
    moved_on: fn(RunStatus) -> bool,
) -> Result<bool, ControlError> {
    Ok(matches!(error, ControlError::Invalid(_))
        && moved_on(observe_run(store, run_id).await?.status))
}

/// Only the worker's container moves a run past launching, by starting it and then ending it, so such a run's container ran; a cancel can end it too, and monitoring then finds no container.
const fn past_launch(status: RunStatus) -> bool {
    !matches!(status, RunStatus::Queued | RunStatus::Launched)
}

impl LaunchRetry {
    /// The wait before the launch after `failed_attempts` failed ones: exponential back-off, capped, and jittered uniformly over the whole delay as `RetryPolicy` jitters.
    fn wait(&self, failed_attempts: u32) -> Duration {
        let growth: f64 = self
            .backoff_multiplier
            .powi(i32::try_from(failed_attempts.saturating_sub(1)).unwrap_or(i32::MAX));
        let delay: f64 = (self.initial_delay_seconds * growth).min(self.max_delay_seconds);
        let fraction: f64 = if self.jitter {
            (RandomState::new().hash_one(failed_attempts) >> 11) as f64 / (1_u64 << 53) as f64
        } else {
            1.0
        };
        Duration::from_secs_f64((delay * fraction).max(0.0))
    }
}

impl Workers {
    /// Launch the waiting run at `index` once its back-off ends; a cancel ends it as cancelled at once unless its worker ended it first. A run that started or ended, or whose container runs or ran, goes to monitoring instead, which drops the worker only once it sees the container stopped, so a container a lost start answer started is never left unwatched. Whether the run ended, so its worker is dropped.
    pub(in crate::workers) async fn relaunch(
        &mut self,
        (store, lease): (&ControlStore, &SchedulerLease),
        index: usize,
        state: &RunObservation,
    ) -> Result<bool, ControlError> {
        let Self {
            active,
            configuration,
            control_variable,
            ..
        } = self;
        let worker = &mut active[index];
        let Some(relaunch) = worker.relaunch.as_ref() else {
            return Ok(false);
        };
        let Some(WorkerChild::Docker(child)) = &worker.child else {
            return Ok(false);
        };
        if past_launch(state.status)
            || matches!(child.try_wait().await, Ok(None | Some(WorkerExit::Code(_))))
        {
            worker.hand_over();
            return Ok(false);
        }
        if state.cancel_requested_at.is_some() {
            if let Err(error) = publish_end(
                (store, lease, &worker.claim),
                None,
                (
                    "launch-cancelled",
                    RunChange::Finished {
                        outcome: RunOutcome::Cancelled,
                        reason: "the run was cancelled while it waited for the container API to launch its worker".into(),
                        reason_code: Some(RunReasonCode::Cancelled),
                        exit_code: None,
                        help: None,
                    },
                ),
            )
            .await
            {
                if !refused_as(store, worker.claim.request.run_id, &error, past_launch).await? {
                    return Err(error);
                }
                worker.hand_over();
                return Ok(false);
            }
            worker.relaunch = None;
            return Ok(true);
        }
        if Instant::now() < relaunch.next_at {
            return Ok(false);
        }
        let bearer: String = relaunch.bearer.clone();
        let Some(location) = configuration.docker.iter().find(|location| {
            location.location_id == worker.claim.request.location_id
                && location.target == worker.claim.request.target
        }) else {
            return Err(ControlError::Invalid(
                "a run waiting to launch has no Docker launcher for its location".into(),
            ));
        };
        drop(writeln!(
            std::io::stderr().lock(),
            "Worker launch for run {} starting (launch {}, attempt {})",
            worker.claim.request.run_id,
            relaunch.launch,
            relaunch.failed_attempts + 1
        ));
        match child
            .launch((store, location), &worker.claim, &bearer, control_variable)
            .await
        {
            Ok(()) => {
                worker.relaunch = None;
                worker.relaunched_at = Some(Instant::now());
                drop(writeln!(
                    std::io::stderr().lock(),
                    "Worker launched for run {}",
                    worker.claim.request.run_id
                ));
                Ok(false)
            }
            Err(LaunchFailure::Unavailable(reason)) => {
                worker
                    .wait_to_launch((store, lease), &location.launch_retry, (&bearer, reason))
                    .await
            }
            Err(LaunchFailure::Failed(error)) => {
                worker.relaunch = None;
                worker.record_exit(Some(WorkerExit::Absent));
                worker.launch_failure = Some("docker_launch_failed");
                worker.publish_launch_failure(store, lease).await?;
                Err(error)
            }
        }
    }
}

impl ClaimedWorker {
    /// Whether this worker's launch was interrupted before its container started, as when the scheduler lost its lease or the server stopped between the claim and the launch: its container is missing or never started, the scheduler neither stopped it nor saw its launch fail, it waits for no launch but an untried one that follows an interrupted launch, and its run neither started nor was cancelled, so nothing of the run ran.
    pub(in crate::workers) fn interrupted(
        &self,
        exit: Option<WorkerExit>,
        state: &RunObservation,
    ) -> bool {
        matches!(exit, Some(WorkerExit::Absent))
            && matches!(self.child, Some(WorkerChild::Docker(_)))
            && self.exit.is_none()
            && self.stopping.is_none()
            && self
                .relaunch
                .as_ref()
                .is_none_or(|relaunch| relaunch.launch > 1 && relaunch.failed_attempts == 0)
            && state.cancel_requested_at.is_none()
            && !past_launch(state.status)
    }
}

impl Workers {
    /// Launch the run of the interrupted worker at `index` again under its claim, with a new credential that revokes the earlier launch's, and record which launch comes next; once the run's last allowed launch was interrupted too, end it as a failed launch. The recorded launches are the run's own facts, so the count holds across restarts and new leaders. A run that started or ended meanwhile goes to monitoring. Whether the run ended.
    pub(in crate::workers) async fn resume_launch(
        &mut self,
        (store, lease): (&ControlStore, &SchedulerLease),
        index: usize,
    ) -> Result<bool, ControlError> {
        let worker = &mut self.active[index];
        let Some(WorkerChild::Docker(child)) = &worker.child else {
            return Ok(false);
        };
        let container_id: String = child.name.clone();
        let claim = &worker.claim;
        let run_id = claim.request.run_id;
        let context = AuditContext {
            actor: format!("scheduler/{}", lease.holder),
            granting_role: "scheduler".into(),
            request_id: claim.claim_id,
            ip_address: None,
        };
        let credential = reissue_run_token(
            store,
            &context,
            (run_id, claim.claim_id),
            Utc::now() + TimeDelta::days(7),
        )
        .await?;
        let mut next: Option<u32> = None;
        for attempt in 2..=INTERRUPTED_LAUNCH_LIMIT {
            let recorded = change_run(
                store,
                RunAuthority::Scheduler(lease),
                &RunChangeRequest {
                    event_id: Uuid::new_v5(
                        &claim.claim_id,
                        format!("launch-interrupted-{attempt}").as_bytes(),
                    ),
                    run_id,
                    claim_id: Some(claim.claim_id),
                    change: RunChange::LaunchInterrupted {
                        attempt,
                        max_attempts: INTERRUPTED_LAUNCH_LIMIT,
                    },
                },
            )
            .await;
            match recorded {
                Ok(true) => {
                    next = Some(attempt);
                    break;
                }
                Ok(false) => {}
                Err(error) => {
                    if !refused_as(store, run_id, &error, past_launch).await? {
                        return Err(error);
                    }
                    worker.hand_over();
                    return Ok(false);
                }
            }
        }
        let Some(attempt) = next else {
            let ended = publish_end(
                (store, lease, claim),
                None,
                (
                    "launch-interrupted",
                    RunChange::Finished {
                        outcome: RunOutcome::Failed,
                        reason: format!(
                            "the worker's launch was interrupted {INTERRUPTED_LAUNCH_LIMIT} times before its container started, as when the scheduler lost its lease or the server stopped, so the run never ran"
                        ),
                        reason_code: Some(RunReasonCode::LaunchFailed),
                        exit_code: None,
                        help: None,
                    },
                ),
            )
            .await;
            if let Err(error) = ended {
                if !refused_as(store, run_id, &error, past_launch).await? {
                    return Err(error);
                }
                worker.hand_over();
                return Ok(false);
            }
            drop(writeln!(
                std::io::stderr().lock(),
                "Worker launch for run {run_id} failed: its launch was interrupted {INTERRUPTED_LAUNCH_LIMIT} times before its container started"
            ));
            return Ok(true);
        };
        drop(writeln!(
            std::io::stderr().lock(),
            "Worker launch for run {run_id} was interrupted before its container started; launch attempt {attempt}/{INTERRUPTED_LAUNCH_LIMIT} follows under a new credential"
        ));
        if let Err(error) = publish(
            store,
            lease,
            claim,
            (
                "local-launched",
                RunChange::Launched {
                    container_id: Some(container_id),
                },
            ),
        )
        .await
        {
            if !refused_as(store, run_id, &error, past_launch).await? {
                return Err(error);
            }
            worker.hand_over();
            return Ok(false);
        }
        let now = Instant::now();
        worker.relaunch = Some(Relaunch {
            launch: attempt,
            failed_attempts: 0,
            first_failed: now,
            next_at: now,
            bearer: credential.bearer,
            reason: String::new(),
        });
        Ok(false)
    }
}
