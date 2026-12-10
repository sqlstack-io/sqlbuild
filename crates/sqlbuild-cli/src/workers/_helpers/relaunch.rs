//! A run whose container API didn't answer keeps its claim and launches again after a back-off, until its launcher's retry limits end it.

use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::io::Write;
use std::time::{Duration, Instant};

use sqlbuild_orchestration::runs::models::{RunChange, RunObservation, RunOutcome, RunReasonCode};
use sqlbuild_orchestration::scheduler::models::SchedulerLease;
use sqlbuild_orchestration::store::errors::ControlError;
use sqlbuild_orchestration::store::models::ControlStore;

use crate::workers::_helpers::supervisor::{publish, publish_end, terminal};
use crate::workers::models::{
    ClaimedWorker, LaunchFailure, LaunchRetry, Relaunch, WorkerChild, WorkerExit, Workers,
};

impl ClaimedWorker {
    /// After a launch the container API didn't answer: wait out the next back-off and record it, or end the run once `retry` allows no more attempts; whether the run ended.
    pub(in crate::workers) async fn wait_to_launch(
        &mut self,
        (store, lease): (&ControlStore, &SchedulerLease),
        retry: &LaunchRetry,
        (bearer, reason): (&str, String),
    ) -> Result<bool, ControlError> {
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
        let run_id = self.claim.request.run_id;
        if exhausted {
            let reason = format!(
                "the container API didn't answer {failed_attempts} launch attempts, so the worker never started: {}",
                relaunch.reason
            );
            if let Some(child) = self.child.as_mut() {
                // A start whose answer was lost may have started the container anyway; stop it before its claims are released.
                drop(child.kill().await);
            }
            publish_end(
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
            .await?;
            self.relaunch = None;
            drop(writeln!(
                std::io::stderr().lock(),
                "Worker launch for run {run_id} failed: the container API didn't answer {failed_attempts} attempts"
            ));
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
        publish(
            store,
            lease,
            &self.claim,
            (&format!("launch-retrying-{failed_attempts}"), change),
        )
        .await?;
        Ok(false)
    }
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
    /// Launch the waiting run at `index` once its back-off ends; a cancel ends it as cancelled at once. Whether the run ended, so its worker is dropped.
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
        // A start whose answer was lost may have started the container anyway: once it runs or ran, normal monitoring owns it, so a cancel stops it and its exit ends the run.
        if let Ok(None | Some(WorkerExit::Code(_))) = child.try_wait().await {
            worker.relaunch = None;
            worker.relaunched_at = Some(Instant::now());
            return Ok(false);
        }
        if terminal(state.status) {
            worker.relaunch = None;
            return Ok(true);
        }
        if state.cancel_requested_at.is_some() {
            publish_end(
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
            .await?;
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
