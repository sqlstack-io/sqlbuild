//! A location that checks in but can't get its next generation number can't load new code; at the third failed lookup in a row it reports a failed load.

use std::future::Future;
use std::time::Duration;

use dagnet_store::store::errors::ControlError;
use sqlbuild_core::redaction::main::redact_error_text::redact_error_text;
use sqlbuild_orchestration::platform::models::LocationHealth;
use tokio::time::Instant;
use uuid::Uuid;

use dagnet_commands::terminal::main::write_output::write_output;

use crate::native_commands::_helpers::location::execution::report_location_health;
use crate::native_commands::constants::MAX_LOAD_ERROR_CHARS;
use crate::native_commands::models::{LocationServe, LocationWatch};
use dagnet_commands::argv::models::Stream;

/// Retry the lookup in 5 seconds and, at the third failure in a row, report a failed load with `error`; `None` when stopped first.
pub(crate) async fn failed_lookup(
    options: &LocationServe,
    (bearer, session_id): (&str, Uuid),
    (error, mut watch): (&str, LocationWatch),
    stopped: impl Future<Output = Result<(), ControlError>>,
) -> Result<Option<LocationWatch>, ControlError> {
    watch.retry_at = Some(Instant::now() + Duration::from_secs(5));
    if !watch.lookups.failed() {
        return Ok(Some(watch));
    }
    let error: String = redact_error_text(&format!(
        "the location can't get its next generation number from the server: {error}"
    ))
    .chars()
    .take(MAX_LOAD_ERROR_CHARS)
    .collect();
    drop(write_output(&[(
        Stream::Stderr,
        &format!("Reporting a failed load: {error}\n"),
    )]));
    let deploy = (watch.observed.1.clone(), options.image_id.clone());
    let failed: LocationHealth = lookup_failure_health(watch.lookups, error, deploy);
    tokio::select! {
        result = stopped => { result?; Ok(None) },
        () = report_location_health(options, bearer, session_id, failed) => Ok(Some(watch)),
    }
}

/// A failed load of the generation the location can't get, with `error` and the commit and image it would have loaded.
pub(crate) fn lookup_failure_health(
    lookups: GenerationLookups,
    error: String,
    (git_revision, image_id): (Option<String>, Option<String>),
) -> LocationHealth {
    LocationHealth::CompileFailed {
        generation: lookups.next_generation(),
        rules: None,
        error: Some(error),
        git_revision,
        image_id,
    }
}

use dagnet_commands::location::models::GenerationLookups;
