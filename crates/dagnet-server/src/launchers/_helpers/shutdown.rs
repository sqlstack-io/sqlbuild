use crate::launchers::models::{StoppingWorker, WorkerChild};
use crate::runs::main::liveness::observe_run::observe_run;
use dagnet_cli::workers::models::WorkerExit;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;
use std::io::Write;
use std::time::{Duration, Instant};
/// Why every worker stops when the server shuts down.
const SHUTDOWN_CAUSE: &str = "the server was shutting down";

impl StoppingWorker<'_> {
    /// Whether this worker's launch was interrupted before its container started, as when the scheduler lost its lease or the server stopped between the claim and the launch: its container is missing or never started, the scheduler neither stopped it nor saw its launch fail, it waits for no launch but an untried one that follows an interrupted launch, and its run neither started nor was cancelled, so nothing of the run ran.
    #[must_use]
    pub fn interrupted(
        &self,
        exit: Option<WorkerExit>,
        state: &crate::worker::models::RunObservation,
    ) -> bool {
        matches!(exit, Some(WorkerExit::Absent))
            && matches!(self.child.as_ref(), Some(WorkerChild::Docker(_)))
            && !self.exited
            && self.stopping.is_none()
            && self
                .relaunch
                .is_none_or(|relaunch| relaunch.launch > 1 && relaunch.failed_attempts == 0)
            && state.cancel_requested_at.is_none()
            && !crate::groups::models::RunStatus::past_launch(state.status)
    }

    /// Sends a local worker SIGTERM, or kills it when that fails, so every worker's Python steps stop together rather than one worker after another; a container is left running for the next leader. A worker no signal reached keeps no stopping time, so reaping signals it again.
    pub(in crate::launchers) async fn signal_stop(&mut self) -> Result<(), ControlError> {
        let Some(child) = self.child.as_mut() else {
            return Ok(());
        };
        if matches!(child, WorkerChild::Docker(_))
            || self.exited
            || self.relaunch.is_some()
            || self.stopping.is_some()
        {
            return Ok(());
        }
        drop(writeln!(
            std::io::stderr().lock(),
            "Stopping worker for run {}: server shutdown",
            self.run_id
        ));
        if child.terminate().await.is_err() {
            child.kill().await?;
        }
        *self.stopping = Some((Instant::now(), SHUTDOWN_CAUSE));
        Ok(())
    }

    /// Waits for a stopping worker, killing it once `kill_due` says so. Without a control store it can't read the grace its Python steps report, so it is killed after the stop wait.
    pub async fn reap<E: crate::runs::types::StopEvent>(
        &mut self,
        store: Option<&ControlStore>,
        (lease, max_cancel_grace): (Option<&SchedulerLease>, Duration),
    ) -> Result<Option<WorkerExit>, ControlError> {
        let Some(child) = self.child.as_mut() else {
            return Ok(None);
        };
        if self.exited || self.relaunch.is_some() {
            return Ok(None);
        }
        let mut killed = false;
        if self.stopping.is_none() {
            if let Some(exit) = child.try_wait().await? {
                return Ok(Some(exit));
            }
            drop(writeln!(
                std::io::stderr().lock(),
                "Stopping worker for run {}: server shutdown",
                self.run_id
            ));
            if child.terminate().await.is_err() {
                child.kill().await?;
                killed = true;
            }
            *self.stopping = Some((Instant::now(), SHUTDOWN_CAUSE));
        }
        let stopping = self.stopping.map_or_else(Instant::now, |(at, _)| at);
        let run_id = self.run_id;
        let exit = child
            .wait_for_stop(
                (store, lease),
                (stopping, killed),
                max_cancel_grace,
                || async {
                    if let Some(store) = store
                        && let Ok(state) = observe_run::<E>(store, run_id).await
                        && let Some(until) = state.stopping_until
                    {
                        return (until - state.observed_at).to_std().unwrap_or_default();
                    }
                    Duration::ZERO
                },
            )
            .await?;
        Ok(Some(exit))
    }
}
