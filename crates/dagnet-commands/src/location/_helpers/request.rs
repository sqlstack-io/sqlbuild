use crate::person_login::models::LoginHost;
use dagnet_api::api::models::ClientRelease;
use std::io::Error;
use std::time::{Duration, Instant};

use dagnet_server::platform::models::{
    PersonWorkRequest, RepublishCall, RepublishState, RepublishStatus,
};

use uuid::Uuid;

use crate::argv::main::text::text;

use crate::terminal::main::write_output::write_output;

use crate::argv::models::{Namespace, Stream, Value};
use crate::location::_helpers::caller::{call_as, republish_caller};
use crate::location::constants::{REPUBLISH_POLL_SECONDS, REPUBLISH_TIMEOUT_SECONDS};

pub(crate) fn republished(
    host: (LoginHost, fn() -> ClientRelease),
    namespace: &Namespace,
    waits: bool,
) -> Result<RepublishStatus, Error> {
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
        host.0,
        text(namespace, "location_server_url").unwrap_or_default(),
        text(namespace, "login_ca").map(std::path::PathBuf::from),
    )?;
    let request = PersonWorkRequest {
        request_id: Uuid::now_v7(),
        reason: text(namespace, "location_reason")
            .unwrap_or_else(|| "Requested from the CLI".to_owned()),
    };
    let mut status: RepublishStatus = call_as(
        host,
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
        status = call_as(host, &caller, (location, &target), read)?;
    }
    Ok(status)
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
