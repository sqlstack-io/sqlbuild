//! How the server stopped each run's worker, read from the signals it recorded and the end it published rather than stored again.

use std::collections::BTreeMap;

use uuid::Uuid;

use crate::run_core::runs::constants::{RUN_TERMINATED_EVENT, WORKER_SIGNALLED_EVENT};
use crate::run_core::runs::models::ChangeView;
use crate::run_core::runs::models::WorkerStop;
use crate::run_core::runs::types::{RunChangeKind, RunRecordFields, SchedulerEvent};
use dagnet_server::worker::models::WorkerSignal;

/// Each run whose worker the server signalled gets its newest SIGTERM with that one's grace, its newest SIGKILL, and the exit code of the end the server published.
pub(crate) fn worker_stops<C: RunChangeKind, R: RunRecordFields>(
    runs: &mut [R],
    events: &[SchedulerEvent],
) {
    let mut stops: BTreeMap<Uuid, WorkerStop> = BTreeMap::new();
    let mut exits: BTreeMap<Uuid, i64> = BTreeMap::new();
    for (_, run_id, payload) in events.iter().filter(|(event_type, _, _)| {
        event_type == WORKER_SIGNALLED_EVENT || event_type == RUN_TERMINATED_EVENT
    }) {
        let Ok(Some(change)) = C::stored(payload) else {
            continue;
        };
        match change.view() {
            ChangeView::WorkerSignalled {
                signal,
                at,
                grace_seconds,
            } => {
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
            ChangeView::Finished {
                exit_code: Some(code),
                ..
            } => {
                exits.insert(*run_id, code);
            }
            _ => {}
        }
    }
    for run in runs.iter_mut() {
        let run_id: Uuid = run.run_id();
        run.set_worker_stop(stops.remove(&run_id).map(|stop| WorkerStop {
            exit_code: exits.get(&run_id).copied(),
            ..stop
        }));
    }
}
