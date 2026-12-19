//! Control-store failures; callers must not publish a successful state after one.

use crate::store::constants::{CLOSED_BEFORE_SSL_ANSWER, QUERY_CANCELED_CODE};
use crate::store::models::LeaseStep;

/// A rejected control-plane operation or failed durable write.
#[derive(Debug, thiserror::Error)]
pub enum ControlError {
    #[error("control store: {0}")]
    Database(#[from] sqlx_core::Error),
    #[error("control store: {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// A read ran past PostgreSQL's statement limit and was cancelled: that read's own failure, which leaves the control database's health alone.
    #[error("control store read ran past its time limit: {0}")]
    ReadTimedOut(sqlx_core::Error),
    /// Other writers in this process held the PostgreSQL writer lock for longer than a statement may wait for it; the text names the writer that still held it.
    #[error("control store: other writers held the writer lock for over {} s{}", .0.as_secs(), .1)]
    WriterTurnTimedOut(std::time::Duration, String),
    #[error("writer budget exceeded while performing {0}")]
    WriterBudgetExceeded(String),
    #[error("writer statement limit exceeded while performing {0}")]
    WriterStatementBudgetExceeded(String),
    #[error("the job group kept changing while preparing the member retry; retry the request")]
    GroupChanged,
    #[error("control-store worker failed: {0}")]
    Worker(#[from] tokio::task::JoinError),
    #[error("control-store filesystem: {0}")]
    Io(#[from] std::io::Error),
    #[error("run output store: {0}")]
    OutputStore(#[from] object_store::Error),
    #[error("invalid control-plane data: {0}")]
    Invalid(String),
    /// The worker launcher's API failed or didn't answer, such as Docker or Podman restarting; the scheduler retries with back-off and reports the launcher degraded.
    #[error("worker launcher unavailable: {0}")]
    Launcher(String),
    #[error("control-plane operation denied: {reason}; decision {decision_id}")]
    Denied {
        reason: String,
        decision_id: uuid::Uuid,
    },
    #[error("control-store schema is unsupported: {0}")]
    Schema(String),
    /// The location isn't checking in, so work asked of it would wait for nothing; the message says since when.
    #[error("{0}")]
    NotCheckingIn(String),
    /// The location process asking for work or sending warehouse facts hasn't checked in for this target since the server last knew it, such as right after either restarted; its next check-in registers it.
    #[error("{0}")]
    UnregisteredInstance(String),
    #[error("snapshot generation is not newer than the current generation")]
    StaleGeneration,
    /// The scheduler's lease ran out or another server took it; a lease check says which step it fenced.
    #[error("scheduler lease expired or was fenced by another holder{}", ControlError::fenced_during(.0.as_ref()))]
    Fenced(Option<LeaseStep>),
    /// A pinned snapshot's documents no longer decode, such as after a breaking change to their shape; only the run, trigger or request that reads it fails, with a message that says which.
    #[error("{}", ControlError::unreadable_message(run_id.as_ref()))]
    UnreadableSnapshot {
        snapshot_id: uuid::Uuid,
        /// The run that read it, when the reader knows.
        run_id: Option<uuid::Uuid>,
        /// What failed to decode, for logs.
        detail: String,
    },
}

impl ControlError {
    /// What people read for an unreadable snapshot: a run's own message when it names one, otherwise one for the request.
    fn unreadable_message(run_id: Option<&uuid::Uuid>) -> &'static str {
        match run_id {
            Some(_) => crate::store::constants::UNREADABLE_SNAPSHOT,
            None => crate::store::constants::UNREADABLE_PUBLICATION,
        }
    }

    /// The step a fence stopped, after the fence's own message, when a lease check named it.
    fn fenced_during(step: Option<&LeaseStep>) -> String {
        step.map_or_else(String::new, |step| format!(" while {step}"))
    }

    /// This error, naming `run_id` as the run whose snapshot is unreadable; other errors are unchanged.
    #[must_use]
    pub fn for_run(self, run_id: uuid::Uuid) -> Self {
        match self {
            Self::UnreadableSnapshot {
                snapshot_id,
                detail,
                ..
            } => Self::UnreadableSnapshot {
                snapshot_id,
                run_id: Some(run_id),
                detail,
            },
            error => error,
        }
    }

    /// The control store itself failed or the scheduler lost its lease, so no other trigger can carry on either.
    #[must_use]
    pub fn ends_cycle(&self) -> bool {
        matches!(
            self,
            Self::Database(_)
                | Self::Sqlite(_)
                | Self::Worker(_)
                | Self::Io(_)
                | Self::Schema(_)
                | Self::Fenced(_)
        )
    }

    /// A store that is briefly busy or unreachable; the same operation may succeed when retried.
    #[must_use]
    pub fn transient(&self) -> bool {
        match self {
            Self::Database(error) => Self::transient_database(error),
            Self::WriterTurnTimedOut(..) | Self::WriterBudgetExceeded(_) | Self::GroupChanged => {
                true
            }
            Self::Sqlite(rusqlite::Error::SqliteFailure(error, _)) => matches!(
                error.code,
                rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked
            ),
            _ => false,
        }
    }

    /// Whether PostgreSQL stopped a statement of this operation at its statement limit, a write's or a read's.
    #[must_use]
    pub fn timed_out(&self) -> bool {
        match self {
            Self::Database(error) => Self::statement_timed_out(error),
            Self::ReadTimedOut(_) => true,
            _ => false,
        }
    }

    /// Whether PostgreSQL cancelled the statement for running past its statement limit.
    pub(crate) fn statement_timed_out(error: &sqlx_core::Error) -> bool {
        let sqlx_core::Error::Database(error) = error else {
            return false;
        };
        error.code().as_deref() == Some(QUERY_CANCELED_CODE)
            && error.message().contains("statement timeout")
    }

    pub(crate) fn transient_database(error: &sqlx_core::Error) -> bool {
        match error {
            sqlx_core::Error::Io(_)
            | sqlx_core::Error::PoolTimedOut
            | sqlx_core::Error::WorkerCrashed => true,
            sqlx_core::Error::Protocol(message) => message.starts_with(CLOSED_BEFORE_SSL_ANSWER),
            sqlx_core::Error::Database(error) => error.code().is_some_and(|code| {
                code.starts_with("08")
                    || code.starts_with("53")
                    || matches!(code.as_ref(), "57P01" | "57P02" | "57P03" | "55P03")
            }),
            _ => false,
        }
    }
}
