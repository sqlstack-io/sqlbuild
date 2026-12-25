//! Shapes shared inside the warehouse-history domain.

/// A page of a run's events: after this storage cursor, at most this many, of these types or of every type when none.
pub(crate) type RunEventPage<'a> = (i64, u32, &'a [String]);
