//! Launchers share physical exit observation and termination, not durable lifecycle authority.

use dagnet_store::store::errors::ControlError;

use dagnet_process::ownership::main::{stop_worker::stop_worker, worker_exited::worker_exited};

use crate::launchers::main::terminate_child::terminate_child;
use crate::launchers::models::WorkerChild;
use dagnet_cli::workers::main::exit_code::exit_code;
use dagnet_cli::workers::models::WorkerExit;

impl WorkerChild {
    pub async fn try_wait(&mut self) -> Result<Option<WorkerExit>, ControlError> {
        match self {
            Self::Local(child) => Ok(child
                .try_wait()?
                .map(|exit| WorkerExit::Code(exit_code(exit)))),
            Self::RecoveredLocal(owner) => Ok(worker_exited(owner)?.then_some(WorkerExit::Absent)),
            Self::Docker(child) => child.try_wait().await,
        }
    }

    pub async fn wait(&mut self) -> Result<WorkerExit, ControlError> {
        if let Self::Local(child) = self {
            return Ok(WorkerExit::Code(exit_code(child.wait().await?)));
        }
        loop {
            if let Some(exit) = self.try_wait().await? {
                return Ok(exit);
            }
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
    }

    pub async fn terminate(&mut self) -> Result<(), ControlError> {
        match self {
            Self::Local(child) => terminate_child(child, false),
            Self::RecoveredLocal(owner) => Ok(stop_worker(owner, false)?),
            Self::Docker(child) => child.signal("SIGTERM").await,
        }
    }

    pub async fn kill(&mut self) -> Result<(), ControlError> {
        match self {
            Self::Local(child) => {
                terminate_child(child, true)?;
                child.start_kill()?;
                Ok(())
            }
            Self::RecoveredLocal(owner) => Ok(stop_worker(owner, true)?),
            Self::Docker(child) => child.signal("SIGKILL").await,
        }
    }
}

use crate::launchers::constants::STOPPING_CHECK_INTERVAL;
use crate::worker::main::kill_due::kill_due;
use dagnet_control::scheduler::constants::RENEW_INTERVAL_SECONDS;
use dagnet_control::scheduler::main::renew_lease::renew_lease;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_store::store::models::ControlStore;
use std::io::Write;
use std::time::{Duration, Instant};
impl WorkerChild {
    pub async fn wait_for_stop<F: Future<Output = Duration>>(
        &mut self,
        (store, lease): (Option<&ControlStore>, Option<&SchedulerLease>),
        (stopping, mut killed): (Instant, bool),
        max_cancel_grace: Duration,
        stopping_left: impl Fn() -> F,
    ) -> Result<WorkerExit, ControlError> {
        let mut renew = tokio::time::interval(Duration::from_secs(RENEW_INTERVAL_SECONDS));
        let mut check = tokio::time::interval(STOPPING_CHECK_INTERVAL);
        loop {
            tokio::select! {
                exit = self.wait() => return exit,
                _ = check.tick(), if !killed => {
                    let stopping_left = stopping_left().await;
                    if kill_due(stopping.elapsed(), stopping_left, max_cancel_grace) {
                        self.kill().await?;
                        killed = true;
                    }
                }
                _ = renew.tick(), if store.is_some() && lease.is_some() => {
                    if let (Some(store), Some(lease)) = (store, lease)
                        && renew_lease(store, lease).await.is_err()
                    {
                        drop(writeln!(std::io::stderr().lock(), "Scheduler lease renewal failed during worker shutdown"));
                    }
                }
            }
        }
    }
}
