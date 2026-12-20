//! A failed control database operation, classified for the people and logs that read it.

use serde::{Deserialize, Serialize};

/// Which kind of control database failure an error is; the sentence people read follows from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ControlCauseCase {
    /// The database host's name doesn't resolve.
    NameLookup,
    /// The connection was refused, timed out or dropped.
    Unreachable,
    /// The database refused the configured login.
    LoginRejected,
    /// The database has no free connections for this server.
    NoFreeConnections,
    /// The database is shutting down or starting up.
    Restarting,
    /// Every pooled connection stayed busy for the whole wait.
    PoolExhausted,
    /// Another process holds the SQLite database's lock.
    Locked,
    /// The database cut off a server session: a statement ran past its limit, or a transaction sat idle past its own.
    SessionCutOff,
    /// Any other control database error, read by its own message.
    Other,
}

/// A failed control database operation as it is reported: the sentence, its case and each cause's own message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ControlCause {
    pub case: ControlCauseCase,
    /// What people read, such as "Can't reach the control database: db.internal doesn't resolve (DNS)".
    pub message: String,
    /// The error and each of its sources, by their own messages; for administrators and the server log.
    pub chain: Vec<String>,
    /// Whether the same operation may succeed when retried.
    pub transient: bool,
    /// The pool's wait ran out, which is a full pool or a database that can't be reached.
    pub waited_for_pool: bool,
}

impl ControlCause {
    /// This cause at `target`, whose pool is `pool_full` or not, with the sentence that names it.
    #[must_use]
    pub fn at(self, target: &ControlTarget, pool_full: bool) -> Self {
        let case = match self.case {
            ControlCauseCase::Unreachable | ControlCauseCase::PoolExhausted
                if self.waited_for_pool =>
            {
                if pool_full {
                    ControlCauseCase::PoolExhausted
                } else {
                    ControlCauseCase::Unreachable
                }
            }
            case => case,
        };
        Self {
            case,
            message: crate::causes::_helpers::sentence::sentence(case, target, &self.chain[0]),
            ..self
        }
    }

    /// Whether the control database can't be used while this lasts: a failure a retry may outlast, or a refused login.
    #[must_use]
    pub fn unavailable(&self) -> bool {
        self.transient || self.case == ControlCauseCase::LoginRejected
    }
}

/// Where the control database is, for the sentences that name it; read from its URL, never its password.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ControlTarget {
    pub host: Option<String>,
    pub port: Option<u16>,
    pub user: Option<String>,
    /// The pool's connection limit.
    pub connections: u32,
    /// How long a request waits for a pooled connection, in seconds.
    pub wait_seconds: u64,
}
