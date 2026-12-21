//! The database timestamps claims and heartbeats; only a local relaunch uses elapsed time.

use std::time::Instant;

use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_server::groups::models::RunStatus;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use sqlbuild_orchestration::runs::models::{RunChange, RunOutcome, RunReasonCode};

use sqlbuild_orchestration::worker::types::RunObservation;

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
    state.stop_reason(
        matches!(state.status, RunStatus::Queued | RunStatus::Launched),
        relaunched_at,
    )
}
