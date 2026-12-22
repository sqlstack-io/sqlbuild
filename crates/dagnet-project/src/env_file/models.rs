use std::path::PathBuf;

/// The env file the project and target choose, before it is read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnvFileChoice {
    /// The resolved path; `None` when `env_file = ""` turns loading off.
    pub path: Option<PathBuf>,
    /// The path as written, such as `.env`, for messages.
    pub display: String,
    /// Whether `env_file` was set; a missing file is then an error rather than skipped.
    pub configured: bool,
    /// Where it was set, such as `[targets.uat] env_file in the project file`.
    pub setting: String,
}

/// Where the chosen path came from, for `EnvFileChoice::setting`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChoiceSource {
    pub text: Option<String>,
    pub target: Option<String>,
    pub project_dir: PathBuf,
}
