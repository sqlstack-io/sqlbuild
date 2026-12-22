use std::path::PathBuf;
/// The outcome a diagnostic line reports (`DebugCheckStatus`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DebugStatus {
    Ok,
    /// Worth fixing, but the report still succeeds, such as a provider secret this machine lacks.
    Warn,
    Error,
    Skip,
}

impl DebugStatus {
    /// The status value shown in text and JSON output.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Ok => "OK",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
            Self::Skip => "SKIP",
        }
    }
}

/// One diagnostic line: a label, a message and an optional check status.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DebugLine {
    pub label: String,
    pub message: String,
    pub status: Option<DebugStatus>,
    pub status_message: Option<String>,
}

impl DebugLine {
    pub fn resolved(label: &str, message: &str, status_message: &str) -> Self {
        Self::checked(label, message, (DebugStatus::Ok, Some(status_message)))
    }

    /// A line without a check status.
    #[must_use]
    pub fn plain(label: &str, message: &str) -> Self {
        Self {
            label: label.to_owned(),
            message: message.to_owned(),
            status: None,
            status_message: None,
        }
    }

    /// A line with a check status and an optional status message.
    #[must_use]
    pub fn checked(
        label: &str,
        message: &str,
        (status, status_message): (DebugStatus, Option<&str>),
    ) -> Self {
        Self {
            label: label.to_owned(),
            message: message.to_owned(),
            status: Some(status),
            status_message: status_message.map(str::to_owned),
        }
    }
}

/// The interpreter and platform the command runs on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DebugRuntime {
    pub version: Option<String>,
    pub python_version: String,
    pub python_path: String,
    pub os_info: String,
}

/// One discovered provider.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DebugProvider {
    pub name: String,
    pub relative_path: String,
    pub class_name: String,
    /// Each secret setting's environment variable and whether the environment sets it.
    pub secrets: Vec<(String, bool)>,
    /// The secret variables the project env file set, by name.
    pub from_env_file: Vec<String>,
}

/// Which env file a process tree loaded, without any values.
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

/// The project configuration files `debug` reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DebugConfigFiles {
    pub project_file: PathBuf,
    /// The local config file, when it exists.
    pub local_file: Option<PathBuf>,
}
