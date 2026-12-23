//! How the server stopped each run's worker, read from the signals it recorded and the end it published rather than stored again.

use crate::run_core::runs::types::RunChangeKind;
use std::collections::BTreeMap;

use uuid::Uuid;

use crate::run_core::runs::models::WorkerStop;
use crate::run_core::runs::types::SchedulerEvent;
use crate::runs::constants::{RUN_TERMINATED_EVENT, WORKER_SIGNALLED_EVENT};
use crate::runs::models::{RunChange, RunRecord};
use dagnet_server::worker::models::WorkerSignal;

/// Each run whose worker the server signalled gets its newest SIGTERM with that one's grace, its newest SIGKILL, and the exit code of the end the server published.
pub(crate) fn worker_stops(runs: &mut [RunRecord], events: &[SchedulerEvent]) {
    let mut stops: BTreeMap<Uuid, WorkerStop> = BTreeMap::new();
    let mut exits: BTreeMap<Uuid, i64> = BTreeMap::new();
    for (_, run_id, payload) in events.iter().filter(|(event_type, _, _)| {
        event_type == WORKER_SIGNALLED_EVENT || event_type == RUN_TERMINATED_EVENT
    }) {
        match RunChange::stored(payload) {
            Ok(Some(RunChange::WorkerSignalled {
                signal,
                at,
                grace_seconds,
            })) => {
                let stop = stops.entry(*run_id).or_default();
                match signal {
                    WorkerSignal::Terminate if stop.sigterm_at.is_none_or(|seen| at > seen) => {
                        stop.sigterm_at = Some(at);
                        stop.grace_seconds = grace_seconds;
                    }
                    WorkerSignal::Kill if stop.sigkill_at.is_none_or(|seen| at > seen) => {
                        stop.sigkill_at = Some(at);
                    }
                    _ => {}
                }
            }
            Ok(Some(RunChange::Finished {
                exit_code: Some(code),
                ..
            })) => {
                exits.insert(*run_id, code);
            }
            _ => {}
        }
    }
    for run in runs.iter_mut() {
        run.worker_stop = stops.remove(&run.run_id).map(|stop| WorkerStop {
            exit_code: exits.get(&run.run_id).copied(),
            ..stop
        });
    }
}
