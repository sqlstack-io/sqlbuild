//! What a `sqb dev` session owns: how to run `sqb` for the project.

use std::collections::HashSet;
use std::path::PathBuf;

use uuid::Uuid;

use crate::dev_session::types::SeenRuns;

/// What the run feed keeps between polls: the runs seen and their last status, none before the first listing; whether the last listing failed; and the unreadable runs already warned about.
#[derive(Debug, Default)]
pub(crate) struct RunFeed {
    pub(crate) seen: Option<SeenRuns>,
    pub(crate) failing: bool,
    pub(crate) warned: HashSet<Uuid>,
}

/// The `sqb` executable, project and target the foreground connection check runs with.
#[derive(Clone, Debug)]
pub(crate) struct DevProject {
    pub(crate) executable: PathBuf,
    pub(crate) project: PathBuf,
    pub(crate) target: String,
}
