//! When a location asks for named work next, how it reports a result, what a failed work request does, and whether the project's files are still the ones watched.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{DateTime, Utc};
use sqlbuild_cache::project_snapshot::models::PathStamp;
use sqlbuild_orchestration::api::errors::ClientError;
use sqlbuild_orchestration::platform::models::{
    LocationWorkClaim, LocationWorkClient, LocationWorkPoll, LocationWorkResult,
};
use sqlbuild_orchestration::store::errors::ControlError;
use tokio::time::Instant;
use uuid::Uuid;

use crate::argv::models::Stream;
use crate::native_commands::_helpers::command::paths::location_files;
use crate::native_commands::_helpers::command::terminal::write_output;
use crate::native_commands::constants::LOCATION_WORK_IDLE_POLL;
use crate::native_commands::models::{LocationWorkTurn, WorkRefusals};
use crate::native_commands::types::WatchedFiles;

/// A misconfigured or rejected sign-in stops the location instead of being retried.
pub(crate) fn refuse_rejected_sign_in(error: &ClientError) -> Result<(), ControlError> {
    if matches!(error, ClientError::Configuration(_))
        || matches!(error, ClientError::Rejected(status) if matches!(status.as_u16(), 401 | 403))
    {
        return Err(ControlError::Invalid(error.to_string()));
    }
    Ok(())
}

/// A failed work request: a rejected sign-in stops the location; anything else is retried, and logged when its reason differs from the last one logged.
fn work_error(error: &ClientError, refusals: &mut WorkRefusals) -> Result<(), ControlError> {
    refuse_rejected_sign_in(error)?;
    if refusals.failed(&refusal_reason(error), Instant::now()) {
        drop(write_output(&[(
            Stream::Stderr,
            &format!("Location work request failed: {error}\n"),
        )]));
    }
    Ok(())
}

/// A work request the server answered: logs that requests work again after a streak of failures.
fn work_accepted(refusals: &mut WorkRefusals) {
    if let Some(lasted) = refusals.accepted(Instant::now()) {
        drop(write_output(&[(
            Stream::Stderr,
            &format!(
                "Location work requests accepted again after {} s.\n",
                lasted.as_secs()
            ),
        )]));
    }
}

/// Ask the server for work: the claim it gave, if any, and `refusals` after its answer.
pub(crate) async fn poll_work(
    client: &LocationWorkClient,
    poll: &LocationWorkPoll,
    refusals: WorkRefusals,
) -> Result<(Option<LocationWorkClaim>, WorkRefusals), ControlError> {
    let answer = client.poll(poll).await;
    let refusals = count_work_answer(&answer, refusals)?;
    Ok((answer.unwrap_or_default(), refusals))
}

/// The local instant a claim's lease ends at `lease_expires_at`, or now when it already has.
pub(crate) fn lease_deadline(lease_expires_at: DateTime<Utc>) -> Instant {
    Instant::now() + (lease_expires_at - Utc::now()).to_std().unwrap_or_default()
}

/// `refusals` after a work request's answer, logging a new reason for failing or the end of a streak of failures; a rejected sign-in stops the location.
fn count_work_answer<T>(
    answer: &Result<T, ClientError>,
    mut refusals: WorkRefusals,
) -> Result<WorkRefusals, ControlError> {
    match answer {
        Ok(_) => work_accepted(&mut refusals),
        Err(error) => work_error(error, &mut refusals)?,
    }
    Ok(refusals)
}

/// Report `result` until the server takes it, refuses it or the lease ends at `deadline`; `refusals` as counted, or `None` when the location stopped first.
pub(crate) async fn acknowledge_work(
    (client, request_id, result): (&LocationWorkClient, Uuid, &LocationWorkResult),
    (deadline, mut refusals): (Instant, WorkRefusals),
    mut stopped: std::pin::Pin<&mut impl Future<Output = Result<(), ControlError>>>,
) -> Result<Option<WorkRefusals>, ControlError> {
    while Instant::now() < deadline {
        let completed = tokio::select! {
            result = stopped.as_mut() => { result?; return Ok(None); },
            () = tokio::time::sleep_until(deadline) => break,
            result = client.complete(request_id, result) => result,
        };
        refusals = count_work_answer(&completed, refusals)?;
        match completed {
            Ok(_) => {
                drop(write_output(&[(
                    Stream::Stderr,
                    "Location work completed.\n",
                )]));
                return Ok(Some(refusals));
            }
            Err(error) if matches!(error.status(), Some(status) if status.is_client_error()) => {
                break;
            }
            Err(_) => {}
        }
        tokio::select! {
            result = stopped.as_mut() => { result?; return Ok(None); },
            () = tokio::time::sleep(Duration::from_secs(1)) => {},
        }
    }
    drop(write_output(&[(
        Stream::Stderr,
        "Location work acknowledgement expired; check the server result before retrying.\n",
    )]));
    Ok(Some(refusals))
}

/// What makes two failures the same: the error without the request ID that differs on every refusal.
fn refusal_reason(error: &ClientError) -> String {
    match error {
        ClientError::Refused {
            status,
            reason,
            code,
            field,
            ..
        } => format!("{status} {code:?} {field:?} {reason}"),
        other => other.to_string(),
    }
}

/// Whether the project's files are still the ones watched, apart from the `written` files the work itself wrote.
pub(crate) fn files_unchanged(
    root: &Path,
    (rules, (local_files, output_folders), observed): WatchedFiles<'_>,
    written: &[PathBuf],
) -> bool {
    let mut excluded: Vec<PathBuf> = local_files.to_vec();
    excluded.extend_from_slice(written);
    let expected: Vec<PathStamp> = observed
        .iter()
        .filter(|stamp| !written.contains(&root.join(&stamp.relative_path)))
        .cloned()
        .collect();
    location_files(root, rules, (&excluded, output_folders)) == expected
}

/// When to check for named work next: at once after a turn that claimed work, else after the idle interval.
pub(in crate::native_commands) fn next_work_check(
    turn: &LocationWorkTurn,
    now: Instant,
) -> Instant {
    if turn.claimed {
        now
    } else {
        now + LOCATION_WORK_IDLE_POLL
    }
}
