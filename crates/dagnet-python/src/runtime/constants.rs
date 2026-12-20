//! Python frames and codecs used by the runtime.

pub(crate) const CONSTRUCTING_MODULES: [&str; 2] = [
    "dagnet.orchestration_declarations.models.authoring",
    "dataclasses",
];
pub(crate) const SURROGATE_PASS: &str = "surrogatepass";
pub(crate) const UTF8: &str = "utf-8";
pub(crate) const MAX_ATTEMPTS_TOO_LOW: &str = "RetryPolicy max_attempts must be at least 1";
pub(crate) const INITIAL_DELAY_NEGATIVE: &str =
    "RetryPolicy initial_delay_seconds must be non-negative";
pub(crate) const BACKOFF_TOO_LOW: &str = "RetryPolicy backoff_multiplier must be at least 1";
pub(crate) const MAX_DELAY_NEGATIVE: &str = "RetryPolicy max_delay_seconds must be non-negative";
pub(crate) const MAX_ELAPSED_NEGATIVE: &str =
    "RetryPolicy max_elapsed_seconds must be non-negative";
pub(crate) const RETRY_ON_NOT_EXCEPTIONS: &str =
    "RetryPolicy retry_on must contain exception classes";
