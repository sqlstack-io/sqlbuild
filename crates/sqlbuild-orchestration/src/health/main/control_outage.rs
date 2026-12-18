//! Whether a control database failure is an outage to wait out, by the rule the server's health reports.

use dagnet_store::causes::main::control_cause::control_cause;
use dagnet_store::causes::models::{ControlCause, ControlTarget};
use dagnet_store::store::errors::ControlError;

/// Whether `error` is the control database being unavailable: a failure a retry may outlast, a refused login, which lasts until the credentials are put right, or a statement stopped at its limit while the database was busy, read or write. The server's long-running roles wait these out while health says why, instead of stopping the server.
#[must_use]
pub fn control_outage(error: &ControlError) -> bool {
    error.timed_out()
        || control_cause(error, (&ControlTarget::default(), false))
            .as_ref()
            .is_some_and(ControlCause::unavailable)
}
