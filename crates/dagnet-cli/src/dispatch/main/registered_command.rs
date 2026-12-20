//! Resolve a command against the host's registered routes.

use crate::dispatch::models::{Dispatch, Route};

/// An unregistered command leaves dispatch to the caller.
#[must_use]
pub fn registered_command(command: &str, routes: &[(&str, &'static Route)]) -> Dispatch {
    match routes.iter().find(|(name, _)| *name == command) {
        Some((_, route)) => Dispatch::Run(route, None),
        None => Dispatch::Nothing,
    }
}
