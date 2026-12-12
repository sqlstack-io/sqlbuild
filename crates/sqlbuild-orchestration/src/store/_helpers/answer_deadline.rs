//! How long the server waits for the control database to answer, so a half-open connection fails instead of holding a writer for ever.

use std::time::Duration;

use crate::store::constants::{ANSWER_MARGIN, LONG_TRANSACTION_TIMEOUT, STATEMENT_TIMEOUT};
use crate::store::errors::ControlError;
use crate::store::models::TransactionMode;

/// `request`'s result, or an unreachable-database error once it hasn't answered within `limit`.
pub(crate) async fn within<T, E: Into<ControlError>>(
    limit: Duration,
    request: impl Future<Output = Result<T, E>>,
) -> Result<T, ControlError> {
    #[cfg(test)]
    let limit = crate::store::tests::answer_deadline_helpers::answer_deadline().unwrap_or(limit);
    match tokio::time::timeout(limit, request).await {
        Ok(result) => result.map_err(Into::into),
        Err(_) => Err(ControlError::Database(sqlx_core::Error::Io(
            std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!(
                    "the control database didn't answer within {}ms",
                    limit.as_millis()
                ),
            ),
        ))),
    }
}

/// The longest a statement in a `mode` transaction waits for an answer: the limit PostgreSQL holds it to, plus time for PostgreSQL's own cancel to arrive.
pub(crate) fn answer_deadline(mode: TransactionMode) -> Duration {
    let limit = match mode {
        TransactionMode::Migrate | TransactionMode::Publish => LONG_TRANSACTION_TIMEOUT,
        TransactionMode::Read | TransactionMode::Write => STATEMENT_TIMEOUT,
    };
    limit + ANSWER_MARGIN
}

/// Whether `error` says the session's connection broke or stopped answering, so nothing more can be sent on it.
pub(crate) fn connection_lost(error: &ControlError) -> bool {
    matches!(error, ControlError::Database(sqlx_core::Error::Io(_)))
}
