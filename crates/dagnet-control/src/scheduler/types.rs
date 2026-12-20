//! Compound scheduler values.

/// The stored scheduler lease's holder, epoch and end.
pub type StoredLease = (uuid::Uuid, i64, chrono::DateTime<chrono::Utc>);
