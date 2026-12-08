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

/// Which env file a process tree loaded, recorded in `SQLBUILD_ENV_FILE_LOADED`; never any value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EnvFileMarker {
    /// The project directory the file was chosen for.
    pub project_dir: String,
    /// The target whose `env_file` was used, `None` without a selected target.
    pub target: Option<String>,
    /// The resolved path, `None` when `env_file = ""` turns loading off.
    pub path: Option<String>,
    /// Whether the file existed and was read.
    pub loaded: bool,
    /// When the file read was last modified, RFC 3339 in UTC; `None` when nothing was read.
    pub modified: Option<String>,
    /// The variables taken from the file, sorted; the file's value wins over the inherited environment's.
    pub names: Vec<String>,
    /// Variables the inherited environment sets to a value other than the file's, sorted.
    pub differing: Vec<String>,
}
