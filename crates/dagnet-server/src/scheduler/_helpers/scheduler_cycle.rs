//! A cycle renews leadership and drains a bounded set of persisted due triggers.
use crate::scheduler::types::SchedulerHost;

use std::time::{Duration, Instant};

use chrono::Utc;

use crate::scheduler::_helpers::drain_due_triggers::{drain_due_triggers, wait_for_next_due};
use crate::scheduler::_helpers::prune_ticks::prune_ticks_when_due;
use crate::scheduler::models::{CycleTimings, SchedulerCycle, SchedulerState};
use dagnet_control::scheduler::constants::RENEW_INTERVAL_SECONDS;
use dagnet_control::scheduler::main::acquire_lease::acquire_lease;
use dagnet_control::scheduler::main::entering::entering;
use dagnet_control::scheduler::main::renew_lease::renew_lease;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlStore;

impl SchedulerState {
    pub async fn scheduler_cycle<H: SchedulerHost>(
        store: &ControlStore,
        mut state: SchedulerState,
    ) -> Result<(SchedulerState, SchedulerCycle), ControlError> {
        let mut timings = CycleTimings {
            started_at: Utc::now(),
            lease: Duration::ZERO,
            triggers: Duration::ZERO,
            monitor: Duration::ZERO,
            prune: Duration::ZERO,
            next_due: Duration::ZERO,
        };
        let phase = Instant::now();
        entering("electing or renewing the scheduler", state.lease.as_ref());
        let renewal = match state.lease.as_ref() {
            Some(lease) => renew_lease(store, lease).await.map(Some),
            None => acquire_lease(store, (state.holder, state.origin.as_deref())).await,
        };
        state.lease = match renewal {
            Ok(lease) => lease,
            Err(ControlError::Fenced(_)) => None,
            Err(error) => return Err(error),
        };
        timings.lease = phase.elapsed();
        if let Some(health) = &state.health {
            health.note_lease(state.lease.as_ref().map(|_| tokio::time::Instant::now()));
        }
        let cycle = SchedulerCycle {
            leader: state.lease.is_some(),
            evaluated: 0,
            ticks: 0,
            unresponsive: 0,
            wait_for: Duration::from_secs(RENEW_INTERVAL_SECONDS),
            wait_from: Instant::now(),
            timings,
        };
        let Some(lease) = state.lease.clone() else {
            return Ok((state, cycle));
        };
        entering("draining due triggers", Some(&lease));
        let phase = Instant::now();
        let (lease, mut cycle) =
            drain_due_triggers::<H>(store, (lease, state.origin.as_deref()), cycle).await?;
        cycle.timings.triggers = phase.elapsed();
        entering("checking running runs for heartbeats", Some(&lease));
        let phase = Instant::now();
        cycle.unresponsive = H::monitor(store, &lease).await?;
        if cycle.unresponsive == H::MONITOR_BATCH_SIZE {
            cycle.wait_for = Duration::ZERO;
        }
        cycle.timings.monitor = phase.elapsed();
        entering("pruning scheduler ticks", Some(&lease));
        let phase = Instant::now();
        state.pruned_at = prune_ticks_when_due::<H>(store, &lease, state.pruned_at).await?;
        state.lease = Some(lease);
        cycle.timings.prune = phase.elapsed();
        entering("reading the next due time", state.lease.as_ref());
        let phase = Instant::now();
        (cycle.wait_for, cycle.wait_from) = wait_for_next_due(store, cycle.wait_for).await?;
        cycle.timings.next_due = phase.elapsed();
        Ok((state, cycle))
    }
}
