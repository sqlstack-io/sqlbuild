//! Database cases and expected scheduler tick outcomes.

pub(crate) use crate::control_store::tests::fault_types::TransactionFault;
use crate::control_store::tests::store_test_types::Backend;
use std::time::Duration;

pub(crate) struct TickTransactionTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_ticks: usize,
    pub(crate) expected_runs: usize,
}

pub(crate) struct TriggerControlsTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_events: usize,
}

pub(crate) struct IdleLauncher;

pub(crate) struct StalledLoopTestCase {
    pub(crate) description: &'static str,
    pub(crate) expected_epochs: [i64; 4],
    pub(crate) expected_step: &'static str,
}

pub(crate) struct StalledLauncher(
    pub(crate) tokio::sync::mpsc::UnboundedSender<dagnet_control::scheduler::models::SchedulerLease>,
);

impl dagnet_server::scheduler::types::RunSandboxWorker for StalledLauncher {
    async fn poll(
        &mut self,
        _store: &dagnet_store::store::models::ControlStore,
        lease: Option<&dagnet_control::scheduler::models::SchedulerLease>,
    ) -> Result<(), dagnet_store::store::errors::ControlError> {
        self.0
            .send(lease.expect("leader").clone())
            .expect("observe poll");
        std::future::pending().await
    }

    async fn shutdown(
        &mut self,
        _store: &dagnet_store::store::models::ControlStore,
        lease: Option<&dagnet_control::scheduler::models::SchedulerLease>,
    ) -> Result<(), dagnet_store::store::errors::ControlError> {
        assert!(lease.is_none(), "no lease after the last stall");
        Ok(())
    }
}

impl dagnet_server::scheduler::types::RunSandboxWorker for IdleLauncher {
    async fn poll(
        &mut self,
        _store: &dagnet_store::store::models::ControlStore,
        _lease: Option<&dagnet_control::scheduler::models::SchedulerLease>,
    ) -> Result<(), dagnet_store::store::errors::ControlError> {
        Ok(())
    }

    async fn shutdown(
        &mut self,
        _store: &dagnet_store::store::models::ControlStore,
        _lease: Option<&dagnet_control::scheduler::models::SchedulerLease>,
    ) -> Result<(), dagnet_store::store::errors::ControlError> {
        Ok(())
    }
}

/// A cycle's phase timings and when the launcher poll after it finished, freeing the loop to sleep.
#[derive(Clone, Debug)]
pub(crate) struct RecordedCycle {
    pub(crate) timings: dagnet_server::scheduler::models::CycleTimings,
    pub(crate) polled_at: chrono::DateTime<chrono::Utc>,
}

/// Records cycle timings; polls take `poll_delay` after a cycle that decided a trigger, as launches do.
pub(crate) struct CycleRecorder<'a> {
    pub(crate) cycles: &'a mut Vec<RecordedCycle>,
    pub(crate) poll_delay: std::time::Duration,
    pub(crate) launching: bool,
}

impl dagnet_server::scheduler::types::RunSandboxWorker for CycleRecorder<'_> {
    async fn poll(
        &mut self,
        _store: &dagnet_store::store::models::ControlStore,
        _lease: Option<&dagnet_control::scheduler::models::SchedulerLease>,
    ) -> Result<(), dagnet_store::store::errors::ControlError> {
        if self.launching {
            tokio::time::sleep(self.poll_delay).await;
        }
        if let Some(cycle) = self.cycles.last_mut() {
            cycle.polled_at = chrono::Utc::now();
        }
        Ok(())
    }

    async fn shutdown(
        &mut self,
        _store: &dagnet_store::store::models::ControlStore,
        _lease: Option<&dagnet_control::scheduler::models::SchedulerLease>,
    ) -> Result<(), dagnet_store::store::errors::ControlError> {
        Ok(())
    }

    fn cycled(&mut self, cycle: &dagnet_server::scheduler::models::SchedulerCycle) {
        self.cycles.push(RecordedCycle {
            timings: cycle.timings.clone(),
            polled_at: cycle.timings.started_at,
        });
        self.launching = cycle.evaluated > 0;
    }
}

/// Fences the first lease it polls with, and stops the loop once it polls under a newer epoch.
pub(crate) struct FencingLauncher<'a> {
    pub(crate) epochs: &'a mut Vec<i64>,
    pub(crate) stop: &'a tokio::sync::watch::Sender<bool>,
}

impl dagnet_server::scheduler::types::RunSandboxWorker for FencingLauncher<'_> {
    async fn poll(
        &mut self,
        store: &dagnet_store::store::models::ControlStore,
        lease: Option<&dagnet_control::scheduler::models::SchedulerLease>,
    ) -> Result<(), dagnet_store::store::errors::ControlError> {
        let Some(lease) = lease else {
            return Ok(());
        };
        self.epochs.push(lease.epoch);
        if self.epochs.len() > 1 {
            if self.epochs.windows(2).any(|pair| pair[1] > pair[0]) {
                self.stop.send_replace(true);
            }
            return Ok(());
        }
        crate::control_store::tests::lease_helpers::expire_lease(store).await;
        dagnet_control::scheduler::main::renew_lease::renew_lease(store, lease)
            .await
            .map(drop)
    }

    async fn shutdown(
        &mut self,
        _store: &dagnet_store::store::models::ControlStore,
        _lease: Option<&dagnet_control::scheduler::models::SchedulerLease>,
    ) -> Result<(), dagnet_store::store::errors::ControlError> {
        Ok(())
    }
}

/// Stops its first poll under a lease at PostgreSQL's statement limit, in a transaction of `mode`, as a busy control database does; at each poll it records whether the server's health shows a scheduler failure, and at its second it stops the loop.
pub(crate) struct TimingOutLauncher<'a> {
    pub(crate) mode: dagnet_store::store::models::TransactionMode,
    pub(crate) health: dagnet_server::health::models::ServerHealth,
    pub(crate) polls: &'a mut Vec<Option<bool>>,
    pub(crate) stop: &'a tokio::sync::watch::Sender<bool>,
}

impl dagnet_server::scheduler::types::RunSandboxWorker for TimingOutLauncher<'_> {
    async fn poll(
        &mut self,
        store: &dagnet_store::store::models::ControlStore,
        lease: Option<&dagnet_control::scheduler::models::SchedulerLease>,
    ) -> Result<(), dagnet_store::store::errors::ControlError> {
        let Some(_) = lease else {
            return Ok(());
        };
        let scheduler = dagnet_server::health::main::health_report::health_report(
            &self.health,
            chrono::Utc::now(),
        )
        .components
        .into_iter()
        .find(|component| {
            component.component == dagnet_server::health::models::HealthComponent::Scheduler
        })
        .map(|component| component.last_failure.is_some());
        self.polls.push(scheduler);
        if self.polls.len() > 1 {
            self.stop.send_replace(true);
            return Ok(());
        }
        let transaction = dagnet_store::store::main::begin::begin(store, self.mode).await?;
        let (transaction, _) = dagnet_store::store::main::query::query(
            transaction,
            "SELECT set_config('statement_timeout', '50ms', true)",
            Vec::new(),
        )
        .await?;
        let (transaction, _) =
            dagnet_store::store::main::query::query(transaction, "SELECT pg_sleep(1)", Vec::new())
                .await?;
        dagnet_store::store::main::commit::commit(transaction).await
    }

    async fn shutdown(
        &mut self,
        _store: &dagnet_store::store::models::ControlStore,
        _lease: Option<&dagnet_control::scheduler::models::SchedulerLease>,
    ) -> Result<(), dagnet_store::store::errors::ControlError> {
        Ok(())
    }
}

pub(crate) struct TimedOutLoopTestCase {
    pub(crate) description: &'static str,
    pub(crate) mode: dagnet_store::store::models::TransactionMode,
    /// Whether the loop ran on to stop cleanly, and whether health showed a scheduler failure at each poll: the first before any cycle ended, the second after the cycle stopped at the statement limit.
    pub(crate) expected_outcome: (bool, Vec<Option<bool>>),
}

/// A scheduling cycle's result as the loop hands it on: when the next is due and whether this server led it.
pub(crate) type CycleResult =
    Result<(tokio::time::Instant, bool), dagnet_store::store::errors::ControlError>;

pub(crate) struct TimeoutStreakTestCase {
    pub(crate) description: &'static str,
    /// Each cycle's result, in order, from within a streak of cycles stopped at the statement limit that has lasted its limit.
    pub(crate) cycles: &'static [fn() -> CycleResult],
    /// Whether the loop starts inside a streak of timeouts, and how long such a streak may last before health fails.
    pub(crate) streak: (bool, Duration),
    /// Whether health shows the scheduler failing after each cycle.
    pub(crate) expected_failing: Vec<bool>,
}

pub(crate) struct FencedLoopTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_rejoined: bool,
}

pub(crate) struct TickRetentionTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_survivors: usize,
}

pub(crate) struct LatestCatchUpTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_ticks: usize,
}

pub(crate) struct FirstTickPrecisionTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_first_tick_minutes_after_start: i64,
    pub(crate) expected_fractional_ticks: usize,
    pub(crate) expected_repeated_occurrences: usize,
}

/// Ways a fault run breaks exactly-once; times passed during an outage are skipped by design.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct FaultAnomalies {
    pub(crate) duplicate_ticks: usize,
    pub(crate) missing_latest_ticks: usize,
    pub(crate) off_schedule_ticks: usize,
    pub(crate) runs_without_exactly_one_tick: usize,
    pub(crate) request_event_mismatch: usize,
    pub(crate) unfenced_stale_writes: usize,
    pub(crate) accepted_duplicate_ticks: usize,
}

pub(crate) struct SchedulerFaultTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_anomalies: FaultAnomalies,
    pub(crate) expected_points_without_a_crash: usize,
}

/// One randomized step: who restarts, whether the lease lapses, which fault is armed, who cycles.
pub(crate) struct FaultStep {
    pub(crate) restart: Option<usize>,
    pub(crate) expire: bool,
    pub(crate) fault: usize,
    pub(crate) cycles: [bool; 2],
}

/// One scheduler cycle at a set database clock, by the leader (0) or the standby (1).
pub(crate) struct ClockCycleStep {
    pub(crate) holder: usize,
    pub(crate) at_seconds: i64,
    pub(crate) expected_leader: bool,
    pub(crate) expected_ticks: usize,
    /// The cycle's wait to the next due time, capped at one renewal interval.
    pub(crate) expected_wait: std::time::Duration,
}

pub(crate) struct SchedulerClockTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    /// Calendar times, in seconds after the test's base time.
    pub(crate) calendar: &'static [i64],
    pub(crate) steps: &'static [ClockCycleStep],
    pub(crate) expected_ticked: &'static [TickedTime],
}

/// A due time that ticked, in seconds after the base time, with how many times it covers and the first and last before its own.
pub(crate) type TickedTime = (i64, Option<(i64, i64, i64)>);

pub(crate) struct SchedulerWakeTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_ticks: usize,
    /// Only a hang misses this: a healthy scheduler decides the time within milliseconds.
    pub(crate) expected_max_decision_delay: chrono::TimeDelta,
    /// Work after the cycle's next-due read, which must not delay the decision past its bound.
    pub(crate) launcher_poll: std::time::Duration,
}

/// What the Scheduler row of server health said when a poll began, and when it began.
pub(crate) struct SchedulerRowAtPoll {
    pub(crate) at: std::time::Instant,
    pub(crate) status: dagnet_server::health::models::HealthStatus,
    pub(crate) reason: Option<String>,
}

/// Loses the lease while renewing it on each of its first `fences` polls, then polls without trouble until it has recorded `fences + 2` polls.
pub(crate) struct RepeatedFenceLauncher<'a> {
    pub(crate) fences: usize,
    pub(crate) health: dagnet_server::health::models::ServerHealth,
    pub(crate) polls: &'a mut Vec<SchedulerRowAtPoll>,
    pub(crate) stop: &'a tokio::sync::watch::Sender<bool>,
}

impl dagnet_server::scheduler::types::RunSandboxWorker for RepeatedFenceLauncher<'_> {
    async fn poll(
        &mut self,
        store: &dagnet_store::store::models::ControlStore,
        lease: Option<&dagnet_control::scheduler::models::SchedulerLease>,
    ) -> Result<(), dagnet_store::store::errors::ControlError> {
        let Some(lease) = lease else {
            return Ok(());
        };
        let report = dagnet_server::health::main::health_report::health_report(
            &self.health,
            chrono::Utc::now(),
        );
        let row = report
            .components
            .into_iter()
            .find(|row| row.component == dagnet_server::health::models::HealthComponent::Scheduler)
            .expect("the scheduler's row");
        self.polls.push(SchedulerRowAtPoll {
            at: std::time::Instant::now(),
            status: row.status,
            reason: row.reason,
        });
        if self.polls.len() >= self.fences + 2 {
            self.stop.send_replace(true);
        }
        if self.polls.len() > self.fences {
            return Ok(());
        }
        crate::control_store::tests::lease_helpers::expire_lease(store).await;
        dagnet_control::scheduler::main::renew_lease::renew_lease(store, lease)
            .await
            .map(drop)
    }

    async fn shutdown(
        &mut self,
        _store: &dagnet_store::store::models::ControlStore,
        _lease: Option<&dagnet_control::scheduler::models::SchedulerLease>,
    ) -> Result<(), dagnet_store::store::errors::ControlError> {
        Ok(())
    }
}

pub(crate) struct RepeatedFenceTestCase {
    pub(crate) description: &'static str,
    pub(crate) backend: Backend,
    pub(crate) expected_statuses: [dagnet_server::health::models::HealthStatus; 5],
    pub(crate) expected_reason: &'static str,
    pub(crate) expected_backoff: Duration,
}
