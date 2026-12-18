//! Internal result rows use native JSON scalars, with UUIDs and timestamps as strings.

pub type Row = std::collections::BTreeMap<String, serde_json::Value>;

/// A host's resolution of one transaction's changes, as `ResolveChanges` returns it.
pub type Resolution = std::pin::Pin<
    Box<
        dyn std::future::Future<
                Output = Result<
                    (
                        crate::store::models::ControlTransaction,
                        crate::store::models::ResolvedChanges,
                    ),
                    crate::store::errors::ControlError,
                >,
            > + Send,
    >,
>;

/// The host's resolution of a transaction's changes, which the store handle carries from when it is opened so no store commits without one.
pub type ResolveChanges = fn(
    crate::store::models::ControlTransaction,
    std::collections::BTreeSet<crate::store::models::ChangeKey>,
) -> Resolution;

/// How a host logs a writer hold over the writer budget: the writer, how long it held the lock and how many statements it ran.
pub type LogLongHold = fn(&crate::store::models::WriterHolder, std::time::Duration, u64);

/// Whether a host stops a writer over its budget between statements or before commit, rolling its transaction back.
pub type StopOverBudget = fn(&crate::store::models::WriterHolder) -> bool;

/// How a host writes one line to its server log.
pub type LogLine = fn(&str);

/// What a host delivers in this process once a SQLite commit succeeds.
pub trait AfterCommit: std::fmt::Debug + Send {
    fn deliver(self: Box<Self>);
}
