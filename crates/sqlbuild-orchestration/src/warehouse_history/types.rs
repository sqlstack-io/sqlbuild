//! Shapes shared inside the warehouse-history domain.

/// Who read, what kind of read, and which run: the key of an audited repeated read.
pub(crate) type AuditKey = (String, String, uuid::Uuid);

/// A page of a run's events: after this storage cursor, at most this many, of these types or of every type when none.
pub(crate) type RunEventPage<'a> = (i64, u32, &'a [String]);

/// The `(message, phase)` failure and the warnings a node's finish reported.
pub(crate) type FinishedReport = ((Option<String>, Option<String>), Vec<String>);
