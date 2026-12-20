//! SQLBuild's names for what it authorizes.

/// Service account keys start with this, so people and secret scanners recognise them.
pub const SERVICE_KEY_PREFIX: &str = "sqbk_";

/// Existing proxy users keep their principal IDs only if this prefix stays unchanged.
pub(crate) const PROXY_PRINCIPAL_PREFIX: &[u8] = b"sqlbuild:trusted-proxy-principal:";
