//! Why a node failed: the one record every failed node result carries.

/// An exception as the code that caught it saw it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RaisedException {
    /// The exception's class name, such as `TimeoutError`.
    pub type_name: String,
    /// Its message, which may be empty.
    pub message: String,
    /// Where it was raised, such as `File "loader.py", line 6, in raw_events`, when known.
    pub place: Option<String>,
}

/// What a failure site knows; `record_failure` turns it into a `FailureRecord` or refuses it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FailureParts {
    pub node: String,
    /// The function that recorded the failure, as `module.qualname`.
    pub code_path: String,
    /// What the site says went wrong, such as `Loader read failed`, or where an exception was lost.
    pub reason: Option<String>,
    pub error: Option<RaisedException>,
    /// The phase the node failed in, such as `read`, `write` or `staging`.
    pub phase: Option<String>,
    pub code: Option<String>,
    /// Longer text than the reason, such as a traceback.
    pub detail: Option<String>,
}

/// Why `node` failed. Only `record_failure` makes one, so every record has a non-empty reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FailureRecord {
    pub node: String,
    pub reason: String,
    pub phase: Option<String>,
    pub code: Option<String>,
    pub error_type: Option<String>,
    pub detail: Option<String>,
    pub code_path: String,
}
