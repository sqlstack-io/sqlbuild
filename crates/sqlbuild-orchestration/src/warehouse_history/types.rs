//! Shapes shared inside the warehouse-history domain.

/// Who read, what kind of read, and which run: the key of an audited repeated read.
pub(crate) type AuditKey = (String, String, uuid::Uuid);

/// A page of a run's events: after this storage cursor, at most this many, of these types or of every type when none.
pub(crate) type RunEventPage<'a> = (i64, u32, &'a [String]);

/// A node error read's decision: the granting role, or the refusal as audited and as shown.
pub(crate) type NodeErrorGrant = Result<String, (String, String)>;

/// Failed nodes' errors by run and node key.
pub(crate) type NodeFailures =
    std::collections::BTreeMap<(uuid::Uuid, String), crate::runs::models::RunNodeFailure>;

/// A failure as read: its run, the snapshot that run built, and the failure before its path is known.
pub(crate) type FoundFailure = (uuid::Uuid, uuid::Uuid, crate::runs::models::RunNodeFailure);
