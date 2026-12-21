//! The host's storage names, independent of any saved session.

/// The OS service and fallback directory relative to the user's home.
#[derive(Debug, Clone, Copy)]
pub struct CredentialStore {
    pub service: &'static str,
    pub directory: &'static str,
}
