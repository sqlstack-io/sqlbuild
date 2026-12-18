//! Execution history rejections, each naming the kind of storage error the host raises.

/// Which kind of storage error a rejection raises in the host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryErrorKind {
    Storage,
    IntegrityConflict,
    InvalidEvent,
    InvalidCursor,
    InvalidFilter,
    InvalidLimit,
    UnsupportedSchemaVersion,
    ProjectionConsistency,
}

/// One rejection and its message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryError {
    pub kind: HistoryErrorKind,
    pub message: String,
}

impl HistoryError {
    /// A rejection of `kind` with `message`.
    pub fn new(kind: HistoryErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}
