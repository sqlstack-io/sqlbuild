//! Why relation-name extraction fails.

/// An internal native failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelationNamesFailure {
    Internal(String),
}
