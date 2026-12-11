//! A run whose container API didn't answer keeps its claim and launches again after a back-off, until its launcher's retry limits end it.

use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::io::Write;
use std::time::{Duration, Instant};

use sqlbuild_orchestration::runs::main::execution::observe_run::observe_run;
use sqlbuild_orchestration::runs::models::{
    RunChange, RunObservation, RunOutcome, RunReasonCode, RunStatus,
};
use sqlbuild_orchestration::scheduler::models::SchedulerLease;
use sqlbuild_orchestration::store::errors::ControlError;
use sqlbuild_orchestration::store::models::ControlStore;
use uuid::Uuid;

use crate::workers::_helpers::supervisor::{publish, publish_end};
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
                self.stopping = Some(Instant::now());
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
        if let Err(error) = publish(
            store,
            lease,
            &self.claim,
            (&format!("launch-retrying-{failed_attempts}"), change),
        )
        .await
        {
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
                worker.launch_failure = Some("docker_launch_failed");
                worker.publish_launch_failure(store, lease).await?;
                Err(error)
            }
        }
    }
}
