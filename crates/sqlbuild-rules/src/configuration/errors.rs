//! Why a project's rules configuration cannot be loaded.

/// Why a project's rules configuration cannot be loaded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RulesConfigLoadError {
    /// The configuration is unreadable or malformed.
    Invalid(String),
}
