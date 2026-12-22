//! The variables this process adds to, or removes from, the environment it was started with.

use std::ffi::OsString;

/// Changes to the inherited environment that in-process `environment_*` reads and every started child see.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EnvironmentOverlay {
    /// Variables set, or replaced, in order.
    pub set: Vec<(OsString, OsString)>,
    /// Inherited variables that are unset.
    pub remove: Vec<OsString>,
}
