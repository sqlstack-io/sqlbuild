//! Keep leadership alive while reaping children, then release only successfully reported claims; a running container's claim, and that of a launch interrupted before its container started, stay for the next leader.

use std::io::Write;
use std::time::{Duration, Instant};

use sqlbuild_orchestration::runs::constants::UNREPORTED_END_KEYS;
use sqlbuild_orchestration::runs::main::execution::observe_run::observe_run;
use sqlbuild_orchestration::runs::models::{RunChange, RunOutcome, RunReasonCode};
use sqlbuild_orchestration::scheduler::constants::RENEW_INTERVAL_SECONDS;
use sqlbuild_orchestration::scheduler::main::renew_lease::renew_lease;
use sqlbuild_orchestration::scheduler::models::SchedulerLease;
use sqlbuild_orchestration::store::errors::ControlError;
use sqlbuild_orchestration::store::models::ControlStore;
use sqlbuild_orchestration::worker::main::kill_due::kill_due;

use crate::workers::_helpers::supervisor::{publish_end, terminal, unreported_exit};
use crate::workers::constants::STOPPING_CHECK_INTERVAL;
use crate::workers::models::{ClaimedWorker, WorkerChild, WorkerExit, Workers};

impl ClaimedWorker {
    /// Sends a local worker SIGTERM, or kills it when that fails, so every worker's Python steps stop together rather than one worker after another; a container is left running for the next leader.
    async fn signal_stop(&mut self) -> Result<(), ControlError> {
        let Some(child) = self.child.as_mut() else {
            return Ok(());
        };
        if matches!(child, WorkerChild::Docker(_))
            || self.exit.is_some()
            || self.relaunch.is_some()
            || self.stopping.is_some()
        {
            return Ok(());
        }
        if child.terminate().await.is_err() {
            child.kill().await?;
        }
        self.stopping = Some(Instant::now());
        Ok(())
    }

    async fn reap(
        &mut self,
        store: &ControlStore,
        (lease, max_cancel_grace): (Option<&SchedulerLease>, Duration),
    ) -> Result<(), ControlError> {
        let Some(child) = self.child.as_mut() else {
            return Ok(());
        };
        if self.exit.is_some() || self.relaunch.is_some() {
            return Ok(());
        }
        let mut killed = false;
        if self.stopping.is_none() {
            if child.terminate().await.is_err() {
                child.kill().await?;
                killed = true;
            }
            self.stopping = Some(Instant::now());
        }
        let stopping = self.stopping.unwrap_or_else(Instant::now);
        let mut renew = tokio::time::interval(Duration::from_secs(RENEW_INTERVAL_SECONDS));
        let mut check = tokio::time::interval(STOPPING_CHECK_INTERVAL);
        let exit = loop {
            tokio::select! {
                exit = child.wait() => break exit?,
                _ = check.tick(), if !killed => {
                    let stopping_left: Duration = observe_run(store, self.claim.request.run_id)
                        .await
                        .ok()
                        .and_then(|state| (state.stopping_until? - state.observed_at).to_std().ok())
                        .unwrap_or_default();
                    if kill_due(stopping.elapsed(), stopping_left, max_cancel_grace) {
                        child.kill().await?;
                        killed = true;
                    }
                }
                _ = renew.tick(), if lease.is_some() => {
                    if let Some(lease) = lease
                        && renew_lease(store, lease).await.is_err()
                    {
                        drop(writeln!(std::io::stderr().lock(), "Scheduler lease renewal failed during worker shutdown"));
                    }
                }
            }
        };
        self.record_exit(Some(exit));
        Ok(())
    }

    async fn finish_shutdown(
        &mut self,
        store: &ControlStore,
        (lease, max_cancel_grace): (Option<&SchedulerLease>, Duration),
    ) -> Result<(), ControlError> {
        self.reap(store, (lease, max_cancel_grace)).await?;
        let state = observe_run(store, self.claim.request.run_id).await?;
        if !terminal(state.status) {
            let lease = lease.ok_or(ControlError::Fenced(None))?;
            let waiting = self.relaunch.is_some();
            let reason: String = if waiting {
                "the server stopped while the run waited for the container API to launch its worker"
                    .into()
            } else if self.child.is_none() {
                "worker launch preparation failed before a child started".into()
            } else {
                unreported_exit(self.exit)
            };
            let lost = (self.child.is_some() && !waiting && state.cancel_requested_at.is_none())
                .then_some((&state, self.exit));
            publish_end(
                (store, lease, &self.claim),
                lost,
                (
                    UNREPORTED_END_KEYS[1],
                    RunChange::Finished {
                        outcome: if state.cancel_requested_at.is_some() {
                            RunOutcome::Cancelled
                        } else {
                            RunOutcome::Failed
                        },
                        reason,
                        reason_code: Some(if state.cancel_requested_at.is_some() {
                            RunReasonCode::Cancelled
                        } else if waiting {
                            RunReasonCode::LauncherUnavailable
                        } else if self.child.is_none() {
                            RunReasonCode::LaunchFailed
                        } else {
                            RunReasonCode::WorkerLost
                        }),
                        exit_code: self.exit.and_then(WorkerExit::code),
                    },
                ),
            )
            .await?;
        }
        Ok(())
    }
}

impl Workers {
    pub(in crate::workers) async fn shutdown_workers(
        &mut self,
        store: &ControlStore,
        lease: Option<&SchedulerLease>,
    ) -> Result<(), ControlError> {
        let mut retrying = false;
        let mut renew = tokio::time::interval(Duration::from_secs(RENEW_INTERVAL_SECONDS));
        let mut renewed = Instant::now();
        for worker in &mut self.active {
            // A worker no signal reached keeps no stopping time, so reaping signals it again and fails the same way.
            if let Err(error) = worker.signal_stop().await {
                drop(writeln!(
                    std::io::stderr().lock(),
                    "Could not signal a worker to stop: {error}"
                ));
            }
        }
        while !self.active.is_empty() {
            let mut failure = None;
            for index in (0..self.active.len()).rev() {
                if renewed.elapsed() >= Duration::from_secs(RENEW_INTERVAL_SECONDS)
                    && let Some(lease) = lease
                {
                    if let Err(error) = renew_lease(store, lease).await {
                        failure = Some(error);
                    }
                    renewed = Instant::now();
                }
                if self.active[index].launch_failure.is_some() {
                    let reported = match lease {
                        Some(lease) => {
                            self.active[index]
                                .publish_launch_failure(store, lease)
                                .await
                        }
                        None => Err(ControlError::Fenced(None)),
                    };
                    if let Err(error) = reported {
                        if matches!(error, ControlError::Fenced(_)) {
                            failure = Some(error);
                        } else {
                            failure.get_or_insert(error);
                        }
                        continue;
                    }
                }
                if let Some(WorkerChild::Docker(child)) = &self.active[index].child {
                    match child.try_wait().await {
                        Ok(None) => {
                            self.active.swap_remove(index);
                            continue;
                        }
                        Ok(exit @ Some(WorkerExit::Absent)) => {
                            let run_id = self.active[index].claim.request.run_id;
                            match observe_run(store, run_id).await {
                                Ok(state) if self.active[index].interrupted(exit, &state) => {
                                    self.active.swap_remove(index);
                                    continue;
                                }
                                Ok(_) => self.active[index].record_exit(exit),
                                Err(error) => {
                                    failure.get_or_insert(error);
                                    continue;
                                }
                            }
                        }
                        Ok(exit) => self.active[index].record_exit(exit),
                        Err(error) => {
                            failure.get_or_insert(error);
                            continue;
                        }
                    }
                }
                match self.active[index]
                    .finish_shutdown(store, (lease, self.max_cancel_grace))
                    .await
                {
                    Ok(()) => {
                        self.active.swap_remove(index);
                    }
                    Err(ControlError::Fenced(step)) => failure = Some(ControlError::Fenced(step)),
                    Err(error) => {
                        failure.get_or_insert(error);
                    }
                }
            }
            if let Some(error @ ControlError::Fenced(_)) = failure {
                return Err(error);
            }
            if failure.is_some() {
                if !retrying {
                    drop(writeln!(
                        std::io::stderr().lock(),
                        "Retrying worker shutdown publication or physical observation; claims remain owned"
                    ));
                    retrying = true;
                }
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_secs(1)) => {},
                    _ = renew.tick(), if lease.is_some() => {
                        if let Some(lease) = lease
                            && matches!(renew_lease(store, lease).await, Err(ControlError::Fenced(_)))
                        {
                            return Err(ControlError::Fenced(None));
                        }
                    }
                }
            }
        }
        if retrying {
            drop(writeln!(
                std::io::stderr().lock(),
                "Worker shutdown recovered; stopped claims released and live containers remain recoverable"
            ));
        }
        Ok(())
    }
}
