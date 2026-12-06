//! A node recorded as failed without saying why, or without an error code.

use std::fmt;

/// Recording `node` as failed from `code_path` was refused: it had no reason or no error code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FailureRecordError {
    pub node: String,
    pub code_path: String,
    /// What the failure lacked: `reason` or `code`.
    pub missing: &'static str,
}

impl fmt::Display for FailureRecordError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "internal error: {} recorded {} as failed without a {}",
            self.code_path, self.node, self.missing
        )
    }
}

impl std::error::Error for FailureRecordError {}
