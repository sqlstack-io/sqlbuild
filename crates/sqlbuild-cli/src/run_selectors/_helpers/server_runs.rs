//! Read the past runs a command names from the server it names.

use std::collections::BTreeSet;
use std::path::Path;

use sqlbuild_orchestration::runs::types::PastRuns;
use uuid::Uuid;

use crate::person_login::main::read_past_runs::read_past_runs;

/// Each run `ids` names, as the server at `origin` (plain HTTP with `allow_http_login`) reads it for `location_id`'s `target`, or why it can't.
pub(crate) fn server_runs(
    (origin, ca, allow_http_login): (&str, Option<&Path>, bool),
    (location_id, target): (Uuid, &str),
    ids: &BTreeSet<String>,
) -> Result<PastRuns, String> {
    let ids: Vec<String> = ids.iter().cloned().collect();
    let read = read_past_runs((origin, ca, allow_http_login), (location_id, target), &ids)
        .map_err(|error| error.to_string())?;
    match read.error {
        Some(error) => Err(error),
        None => Ok(read.runs),
    }
}
