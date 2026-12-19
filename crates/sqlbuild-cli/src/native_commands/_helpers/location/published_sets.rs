//! The discovered sets of the location's latest publication, which plan runtimes compile its project from.

use std::sync::{Arc, Mutex, PoisonError};

use sqlbuild_orchestration::discovered_sets::types::DiscoveredSets;

/// The latest publication's generation and the sets its compile used.
pub(crate) static PUBLISHED_SETS: Mutex<Option<(i64, Arc<DiscoveredSets>)>> = Mutex::new(None);

/// The sets `generation` was published with, while it is the latest publication.
pub(crate) fn published_sets(
    published: &Mutex<Option<(i64, Arc<DiscoveredSets>)>>,
    generation: i64,
) -> Option<Arc<DiscoveredSets>> {
    published
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .filter(|(latest, _)| *latest == generation)
        .map(|(_, sets)| Arc::clone(sets))
}
