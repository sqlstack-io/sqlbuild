//! The database timestamps claims and heartbeats; only a local relaunch uses elapsed time.

use std::time::{Duration, Instant};

use chrono::TimeDelta;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use sqlbuild_orchestration::runs::models::{RunChange, RunOutcome, RunReasonCode, RunStatus};
use sqlbuild_orchestration::worker::constants::WORKER_SILENCE_LIMIT;
use sqlbuild_orchestration::worker::models::RunObservation;

use crate::workers::_helpers::supervisor::publish_end;
use crate::workers::models::ClaimedWorker;
use dagnet_cli::workers::main::unreported_exit::unreported_exit;
use dagnet_cli::workers::models::WorkerExit;

impl ClaimedWorker {
    pub(in crate::workers) async fn finish_unreported(
        &self,
        (store, lease): (&ControlStore, &SchedulerLease),
        state: &RunObservation,
        event: &str,
    ) -> Result<(), ControlError> {
        let cancelled = state.cancel_requested_at.is_some();
        let (code, reason) = self.exit_reason(cancelled);
        let lost = (code == RunReasonCode::WorkerLost).then_some((state, self.exit));
        let finished = RunChange::Finished {
            outcome: if cancelled {
                RunOutcome::Cancelled
            } else {
                RunOutcome::Failed
            },
            reason,
            reason_code: Some(code),
            exit_code: self.exit.and_then(WorkerExit::code),
            help: None,
        };
        publish_end((store, lease, &self.claim), lost, (event, finished)).await
    }

    pub(in crate::workers) fn exit_reason(&self, cancelled: bool) -> (RunReasonCode, String) {
        if cancelled {
            let reason = if self.forced {
                "the cancel was forced, so the worker was killed without waiting for it to stop"
                    .into()
            } else if let Some((_, cause)) = self.stopping {
                format!("the supervisor stopped the worker because {cause}")
            } else {
                unreported_exit(self.exit)
            };
            return (RunReasonCode::Cancelled, reason);
        }
        if self.relaunch.is_some() {
            return (RunReasonCode::LauncherUnavailable, "the server stopped while the run waited for the container API to launch its worker".into());
        }
        if self.child.is_none() {
            return (
                RunReasonCode::LaunchFailed,
                "worker launch preparation failed before a child started".into(),
            );
        }
        if let Some((_, cause)) = self.stopping {
            return (
                RunReasonCode::SupervisorStopped,
                format!("the supervisor stopped the worker because {cause}"),
            );
        }
        let reason = if self.recovered {
            "the control service restarted during this run, and its worker stopped without reporting a result".into()
        } else {
            unreported_exit(self.exit)
        };
        (RunReasonCode::WorkerLost, reason)
    }
}

pub(in crate::workers) fn stop_reason(
    state: &RunObservation,
    relaunched_at: Option<Instant>,
) -> Option<&'static str> {
    if state.force_cancel_requested {
        return Some("a forced cancellation was requested");
    }
    if state.cancel_requested_at.is_some() {
        return Some("a cancellation was requested");
    }
    let now = state.observed_at;
    if matches!(state.status, RunStatus::Queued | RunStatus::Launched)
        && state
            .last_heartbeat_at
            .is_none_or(|last| now - last > TimeDelta::minutes(2))
        && relaunched_at.map_or_else(
            || {
                state
                    .claimed_at
                    .max(state.launch_interrupted_at)
                    .is_some_and(|at| now - at > TimeDelta::minutes(2))
            },
            |at| at.elapsed() > Duration::from_secs(120),
        )
    {
        return Some("the run did not start and no heartbeat arrived for 120 seconds");
    }
    if state.last_heartbeat_at.is_some_and(|last| {
        (now - last)
            .to_std()
            .is_ok_and(|age| age > WORKER_SILENCE_LIMIT)
    }) && relaunched_at.is_none_or(|at| at.elapsed() > WORKER_SILENCE_LIMIT)
    {
        return Some("the worker exceeded the heartbeat silence limit");
    }
    None
}
