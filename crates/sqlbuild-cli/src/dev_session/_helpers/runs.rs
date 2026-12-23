//! Event lines for runs: one when a run starts, one when it ends.

use std::time::Duration;

use dagnet_server::dev_events::models::DevEvent;
use dagnet_server::groups::models::RunStatus;
use dagnet_server::runs::models::UnreadableRun;
use dagnet_store::store::errors::ControlError;
use sqlbuild_orchestration::runs::models::{RunListing, RunRecord};
use sqlbuild_orchestration::run_core::runs::models::RunOrigin;
use uuid::Uuid;

use crate::dev_session::constants::{RUN_UNREADABLE, RUNS_UNREADABLE};
use crate::dev_session::models::RunFeed;
use crate::dev_session::types::SeenRuns;
use dagnet_commands::dev_screen::models::ScreenMessage;

/// The status last seen for each run whose row can't be read now, so a run is not reported as new once its row can be read again.
fn last_seen(seen: Option<&SeenRuns>, unreadable: &[UnreadableRun]) -> Vec<(Uuid, RunStatus)> {
    let Some(seen) = seen else {
        return Vec::new();
    };
    unreadable
        .iter()
        .filter_map(|run| Some((run.run_id, *seen.get(&run.run_id)?)))
        .collect()
}

/// One poll of the run feed: the listing's event lines, and what the feed keeps after it. A failed listing keeps the runs seen and warns once until a listing succeeds again, and a run whose row can't be read is warned about once while the others are reported, so a read the store refuses never stops `sqb dev`.
pub(crate) fn feed_runs(
    feed: RunFeed,
    listed: Result<RunListing, ControlError>,
) -> (Vec<ScreenMessage>, RunFeed) {
    let RunFeed {
        seen,
        failing,
        mut warned,
    } = feed;
    match listed {
        Ok(RunListing { runs, unreadable }) => {
            let kept = last_seen(seen.as_ref(), &unreadable);
            let mut messages: Vec<ScreenMessage> = unreadable
                .into_iter()
                .filter(|run| warned.insert(run.run_id))
                .map(|run| {
                    ScreenMessage::Child(DevEvent::Warning {
                        title: RUN_UNREADABLE.to_owned(),
                        detail: format!(
                            "run {} queued at {}: {}",
                            run.run_id,
                            run.queued_at.to_rfc3339(),
                            run.error
                        ),
                    })
                })
                .collect();
            let (lines, mut now) = run_messages(seen, &runs);
            now.extend(kept);
            messages.extend(lines);
            (
                messages,
                RunFeed {
                    seen: Some(now),
                    failing: false,
                    warned,
                },
            )
        }
        Err(error) => (
            (!failing)
                .then(|| {
                    ScreenMessage::Child(DevEvent::Warning {
                        title: RUNS_UNREADABLE.to_owned(),
                        detail: format!("{error}; run lines resume once the runs can be read"),
                    })
                })
                .into_iter()
                .collect(),
            RunFeed {
                seen,
                failing: true,
                warned,
            },
        ),
    }
}

/// Messages for runs that started or ended since `seen`, and the runs now seen; the first read only records.
pub(crate) fn run_messages(
    seen: Option<SeenRuns>,
    runs: &[RunRecord],
) -> (Vec<ScreenMessage>, SeenRuns) {
    let now: SeenRuns = runs.iter().map(|run| (run.run_id, run.status)).collect();
    let Some(seen) = seen else {
        return (Vec::new(), now);
    };
    let mut messages: Vec<ScreenMessage> = Vec::new();
    for run in runs.iter().rev() {
        let before: Option<RunStatus> = seen.get(&run.run_id).copied();
        if before.is_none() {
            messages.push(ScreenMessage::Run {
                name: run_name(run),
                detail: started_by(run),
                finished: None,
            });
        }
        if run.status.is_terminal() && before.is_none_or(|status| !status.is_terminal()) {
            messages.push(ScreenMessage::Run {
                name: run_name(run),
                detail: format!(
                    "{} \u{b7} {} nodes",
                    outcome(run.status),
                    run.node_counts_json.values().sum::<i64>()
                ),
                finished: Some((
                    matches!(run.status, RunStatus::Success | RunStatus::Warn),
                    run_elapsed(run),
                )),
            });
        }
    }
    (messages, now)
}

/// How a finished run ended, in words.
fn outcome(status: RunStatus) -> &'static str {
    match status {
        RunStatus::Success => "succeeded",
        RunStatus::Warn => "succeeded with warnings",
        RunStatus::Failed => "failed",
        RunStatus::Cancelled => "cancelled",
        RunStatus::Skipped => "skipped",
        RunStatus::Blocked => "blocked by another job",
        RunStatus::Queued | RunStatus::Launched | RunStatus::Running | RunStatus::Unresponsive => {
            "ended"
        }
    }
}

/// `started manually`, `started by schedule nightly` or `started as a rerun`; the trigger is named unless it already names the run.
fn started_by(run: &RunRecord) -> String {
    let trigger: String = match (&run.job_key, &run.trigger_name) {
        (Some(_), Some(name)) => format!(" {name}"),
        _ => String::new(),
    };
    match run.origin {
        RunOrigin::Manual => "started manually".to_owned(),
        RunOrigin::Schedule => format!("started by schedule{trigger}"),
        RunOrigin::Sensor => format!("started by sensor{trigger}"),
        RunOrigin::Rerun => "started as a rerun".to_owned(),
        RunOrigin::Backfill => "started by a backfill".to_owned(),
    }
}

fn run_name(run: &RunRecord) -> String {
    run.job_key
        .clone()
        .or_else(|| run.trigger_name.clone())
        .unwrap_or_else(|| run.kind.as_str().to_owned())
}

fn run_elapsed(run: &RunRecord) -> Duration {
    match (run.started_at, run.ended_at) {
        (Some(started), Some(ended)) => (ended - started).to_std().unwrap_or_default(),
        _ => Duration::ZERO,
    }
}
