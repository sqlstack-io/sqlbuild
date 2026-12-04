//! Results a location's runtime passes between its steps.

use sqlbuild_orchestration::platform::models::PublishedGeneration;

use crate::bindings::_helpers::location_command::types::HeldProject;

/// What a location compile produced, whether or not it published.
#[derive(Debug)]
pub(crate) struct PublishedLocation<'py> {
    /// The publication; `None` when the compile matched the last publication's digest.
    pub(crate) published: Option<PublishedGeneration>,
    /// The project the compile produced.
    pub(crate) project: HeldProject<'py>,
    /// The target's local database files, which a snapshot's file copy leaves out.
    pub(crate) database_files: Vec<String>,
    /// The compiled snapshot's manifest digest.
    pub(crate) digest: String,
}
