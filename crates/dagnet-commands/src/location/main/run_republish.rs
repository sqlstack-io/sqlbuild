//! `location republish`: 0 accepted or published, 1 failed or expired, 2 unanswered or still pending.

use std::io::Error;

use dagnet_server::platform::models::{RepublishState, RepublishStatus};

use crate::argv::main::flag::flag;

use crate::terminal::main::write_output::write_output;

use crate::argv::models::{Namespace, Stream};

use crate::location::_helpers::request::republished;
use crate::person_login::models::LoginHost;
use dagnet_api::api::models::ClientRelease;
pub fn run_republish(host: (LoginHost, fn() -> ClientRelease), namespace: &Namespace) -> i32 {
    drop(write_output(&[(
        Stream::Stderr,
        "Requesting a republish…\n",
    )]));
    let waits: bool = flag(namespace, "location_wait");
    let result: Result<(RepublishStatus, String), Error> = republished(host, namespace, waits)
        .and_then(|status| {
            let document: String = serde_json::to_string(&status).map_err(Error::other)?;
            Ok((status, document))
        });
    match result {
        Ok((status, document)) => {
            let (summary, code): (&str, i32) = match (status.state, waits) {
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
                (Stream::Stderr, &format!("{summary}{detail}\n")),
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
