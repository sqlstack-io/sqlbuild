//! Name each run row a listing couldn't read in the server log, so an operator can find and repair it.

use uuid::Uuid;

use crate::runs::models::RunListing;

/// One log line per run row the listing couldn't read, by its run, location and target, and why; the listing itself returns the same markers to its caller.
pub(crate) fn logged_unreadable_runs(
    listing: RunListing,
    (location_id, target): (Uuid, &str),
) -> RunListing {
    for run in &listing.unreadable {
        eprintln!(
            "run {} of location {location_id}, target {target}: its stored row can't be read, so run listings name it as unreadable: {}",
            run.run_id, run.error
        );
    }
    listing
}
