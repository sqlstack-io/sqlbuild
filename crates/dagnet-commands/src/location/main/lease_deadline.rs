use chrono::{DateTime, Utc};
use tokio::time::Instant;
/// The local instant a claim's lease ends at `lease_expires_at`, or now when it already has.
#[must_use]
pub fn lease_deadline(lease_expires_at: DateTime<Utc>) -> Instant {
    Instant::now() + (lease_expires_at - Utc::now()).to_std().unwrap_or_default()
}
