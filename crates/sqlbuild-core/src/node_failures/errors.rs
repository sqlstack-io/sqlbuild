//! A node recorded as failed without anything that says why.

use std::fmt;

/// Recording `node` as failed from `code_path` was refused because nothing said why it failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FailureRecordError {
    pub node: String,
    pub code_path: String,
}

impl fmt::Display for FailureRecordError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "internal error: {} recorded {} as failed without a reason",
            self.code_path, self.node
        )
    }
}

impl std::error::Error for FailureRecordError {}
