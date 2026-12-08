//! Parse a failed read's retry wait the way `[control] sync_retry_after` accepts it.

/// Whole seconds, at least one; the error completes "<setting> ...".
pub fn sync_retry_seconds(text: &str) -> Result<u64, &'static str> {
    crate::project::_helpers::sections::sync_retry(text)
}
