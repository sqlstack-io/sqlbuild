//! `sqb location republish`: 0 accepted or published, 1 failed or expired, 2 unanswered or still pending, 3 published but an `--expect` not met.

use std::io::Error;
use std::time::{Duration, Instant};

use sqlbuild_orchestration::platform::models::{
    RepublishCall, RepublishExpectation, RepublishRequest, RepublishState, RepublishStatus,
};
use uuid::Uuid;

use crate::argv::models::{Namespace, Stream, Value};
use crate::native_commands::_helpers::command::decision::{flag, text};
use crate::native_commands::_helpers::command::terminal::write_output;
use crate::native_commands::_helpers::location::republish_caller::{call_as, republish_caller};
use crate::native_commands::constants::{REPUBLISH_POLL_SECONDS, REPUBLISH_TIMEOUT_SECONDS};

pub(crate) fn run_republish(namespace: &Namespace) -> i32 {
    drop(write_output(&[(
        Stream::Stderr,
        "Requesting a republish…\n",
    )]));
    let waits: bool = flag(namespace, "location_wait");
    let result: Result<(RepublishStatus, String), Error> =
        republished(namespace, waits).and_then(|status| {
            let document: String = serde_json::to_string(&status).map_err(Error::other)?;
            Ok((status, document))
        });
    match result {
        Ok((status, document)) => {
            let unmet: Vec<String> = status
                .expectations
                .iter()
                .filter(|expectation| !expectation.met)
                .map(|expectation| {
                    let found: String = match (&expectation.error, &expectation.actual) {
                        (Some(error), _) => error.clone(),
                        (None, Some(actual)) => format!("it serves {actual}"),
                        (None, None) => format!("it has no {} tag", expectation.tag),
                    };
                    format!(
                        "Expected set {} to serve {}={}, but {found}\n",
                        expectation.set, expectation.tag, expectation.expected
                    )
                })
                .collect();
            let (summary, code): (&str, i32) = match (status.state, waits) {
                (RepublishState::Published, _) if !unmet.is_empty() => (
                    "Republish published a snapshot, but an expectation wasn't met",
                    3,
                ),
                (RepublishState::Published, _) => ("Republish published a snapshot", 0),
                (RepublishState::Failed, _) => ("Republish failed", 1),
                (RepublishState::Expired, _) => ("Republish expired before a location took it", 1),
                (RepublishState::Pending, false) => ("Republish accepted", 0),
                (RepublishState::Pending, true) => ("Republish is still pending", 2),
            };
            let detail: String = status
                .error
                .map(|error| format!(": {error}"))
                .unwrap_or_default();
            drop(write_output(&[
                (Stream::Stdout, &format!("{document}\n")),
                (
                    Stream::Stderr,
                    &format!("{}{summary}{detail}\n", unmet.concat()),
                ),
            ]));
            code
        }
        Err(error) => {
            drop(write_output(&[(
                Stream::Stderr,
                &format!("Republish request failed: {error}\n"),
            )]));
            2
        }
    }
}

fn republished(namespace: &Namespace, waits: bool) -> Result<RepublishStatus, Error> {
    let location: Uuid = text(namespace, "location_id")
        .unwrap_or_default()
        .parse()
        .map_err(|_| Error::other("--location-id must be a UUID"))?;
    let target: String = text(namespace, "target").unwrap_or_default();
    let timeout: u64 = match namespace.get("location_timeout") {
        Some(Value::Int(seconds)) => seconds
            .parse()
            .map_err(|_| Error::other("--timeout must be a number of seconds, zero or more"))?,
        _ => REPUBLISH_TIMEOUT_SECONDS,
    };
    let deadline: Instant = Instant::now()
        .checked_add(Duration::from_secs(timeout))
        .ok_or_else(|| Error::other("--timeout is too large"))?;
    let caller = republish_caller(
        text(namespace, "location_server_url").unwrap_or_default(),
        text(namespace, "login_ca").map(std::path::PathBuf::from),
    )?;
    let expect: Vec<RepublishExpectation> = expectations(namespace)?;
    if !expect.is_empty() && !waits {
        return Err(Error::other(
            "--expect needs --wait: expectations are checked once the snapshot is published",
        ));
    }
    let request = RepublishRequest {
        request_id: Uuid::now_v7(),
        reason: text(namespace, "location_reason")
            .unwrap_or_else(|| "Requested from the CLI".to_owned()),
        expect,
    };
    let mut status: RepublishStatus = call_as(
        &caller,
        (location, &target),
        RepublishCall::Request(&request),
    )?;
    let mut shown: Option<String> = None;
    while waits && status.state == RepublishState::Pending {
        shown = announce_step(&status, shown);
        let left: u64 = deadline.saturating_duration_since(Instant::now()).as_secs();
        if left == 0 {
            break;
        }
        let read = RepublishCall::Read {
            request_id: request.request_id,
            wait: left.min(REPUBLISH_POLL_SECONDS),
        };
        status = call_as(&caller, (location, &target), read)?;
    }
    Ok(status)
}

/// Each `--expect SET TAG=VALUE`, in the order given.
fn expectations(namespace: &Namespace) -> Result<Vec<RepublishExpectation>, Error> {
    let Some(Value::List(given)) = namespace.get("location_expect") else {
        return Ok(Vec::new());
    };
    given
        .iter()
        .map(|pair| {
            let (set, tag_value): (&str, &str) = match pair {
                Value::List(pair) => match pair.as_slice() {
                    [Value::Str(set), Value::Str(tag_value)] => (set, tag_value),
                    _ => return Err(Error::other("--expect takes SET TAG=VALUE")),
                },
                _ => return Err(Error::other("--expect takes SET TAG=VALUE")),
            };
            let (tag, value) = tag_value
                .split_once('=')
                .filter(|(tag, _)| !tag.is_empty())
                .ok_or_else(|| {
                    Error::other(format!(
                        "--expect {set} {tag_value}: write the tag as TAG=VALUE"
                    ))
                })?;
            Ok(RepublishExpectation {
                set: set.to_owned(),
                tag: tag.to_owned(),
                value: value.to_owned(),
            })
        })
        .collect()
}

/// Write the waiting republish's step to stderr when it differs from the one `shown` last; the step now shown.
fn announce_step(status: &RepublishStatus, shown: Option<String>) -> Option<String> {
    let Some(progress) = &status.progress else {
        return shown;
    };
    let Some(step) = progress
        .step
        .as_ref()
        .filter(|step| shown.as_ref() != Some(*step))
    else {
        return shown;
    };
    drop(write_output(&[(
        Stream::Stderr,
        &format!(
            "Republish pending: {step} ({} s)…\n",
            progress.elapsed_seconds
        ),
    )]));
    Some(step.clone())
}
