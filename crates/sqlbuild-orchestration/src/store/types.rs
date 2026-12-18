//! Internal result rows use native JSON scalars, with UUIDs and timestamps as strings.

pub(crate) type Row = std::collections::BTreeMap<String, serde_json::Value>;

/// A host's resolution of one transaction's changes, as `ResolveChanges` returns it.
pub(crate) type Resolution = std::pin::Pin<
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
pub(crate) type ResolveChanges = fn(
    crate::store::models::ControlTransaction,
    std::collections::BTreeSet<crate::store::models::ChangeKey>,
) -> Resolution;

/// How a host logs a writer hold longer than `LONG_WRITER_HOLD`: the operation that held it, and for how long.
pub(crate) type LogLongHold = fn(&str, std::time::Duration);

/// What a host delivers in this process once a SQLite commit succeeds.
pub(crate) trait AfterCommit: std::fmt::Debug + Send {
    fn deliver(self: Box<Self>);
}
