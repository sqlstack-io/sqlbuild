//! Transport failures are distinct from rejected pinned execution inputs.

use dagnet_run_process::run_process::errors::OutboxError;
use dagnet_run_process::run_process::main::spoken::spoken;
use dagnet_server::run_process::constants::MAX_CONTROL_GRACE;
use dagnet_server::run_process::constants::RUN_PROCESS_SILENCE_LIMIT;

#[derive(Debug, thiserror::Error)]
pub enum WorkerError {
    #[error("invalid run process connection: {0}")]
    Configuration(&'static str),
    #[error("run process API request failed: {0}")]
    Transport(#[from] reqwest::Error),
    #[error("run process API rejected the request with HTTP {0}")]
    Rejected(reqwest::StatusCode),
    /// A server only refuses the shape of a worker's own report when it is older than the worker; the reason it gave, if any.
    #[error(
        "the control server is older than this run process and refused its run report; upgrade the server before its run processes{}",
        .0.as_ref().map(|refusal| format!(": {refusal}")).unwrap_or_default()
    )]
    OlderServer(Option<String>),
    #[error("run process heartbeat could not start: {0}")]
    Heartbeat(#[from] std::io::Error),
    #[error(transparent)]
    Verification(#[from] dagnet_store::store::errors::ControlError),
    #[error("run cancellation was requested before execution")]
    Cancelled,
    /// Part of the execution this worker's release can't read, such as an unknown field or variant, named with where it is.
    #[error("the run request has a part this run process can't read: {0}")]
    UnreadableExecution(String),
    /// The run request has a part this worker's release can't read, so it can't run all of what was asked.
    #[error(
        "this run process runs SQLBuild {version} and can't read a run request from a newer server ({detail}); upgrade the location"
    )]
    NewerServer { version: String, detail: String },
    /// `SQLBUILD_RUN_PROCESS_CONTROL_GRACE` isn't a duration this run process can wait out and still stop before its server would stop it.
    #[error(
        "SQLBUILD_RUN_PROCESS_CONTROL_GRACE is {value:?}; set a duration from 1s to {max}, such as \"5m\", so the run process stops itself before the server stops a run process it hasn't heard from for {silence}",
        max = spoken(&MAX_CONTROL_GRACE),
        silence = spoken(&RUN_PROCESS_SILENCE_LIMIT)
    )]
    ControlGrace { value: String },
    /// The server refused a request and said why, or the run's lifecycle changes could not be delivered: the server refused them or stayed unreachable past the grace period.
    #[error("{0}")]
    Unreported(String),
    /// A change reused the event ID of a different change already queued, which the server would refuse; the first is kept and this one is not sent.
    #[error(
        "run change {event_id} reuses the event ID of a different change queued at position {position}; the first is kept and this one is not sent: {content}"
    )]
    ConflictingChange {
        event_id: uuid::Uuid,
        position: u64,
        content: String,
    },
}

impl WorkerError {
    /// Whether the server may answer the same request later: it was unreachable or busy, rather than refusing it.
    pub fn retryable(&self) -> bool {
        match self {
            Self::Transport(_) => true,
            Self::Rejected(status) => {
                dagnet_api::api::errors::ClientError::retryable_status(*status)
            }
            _ => false,
        }
    }
}

impl From<dagnet_api::api::errors::ClientError> for WorkerError {
    fn from(error: dagnet_api::api::errors::ClientError) -> Self {
        match error {
            dagnet_api::api::errors::ClientError::Configuration(message) => {
                Self::Configuration(message)
            }
            dagnet_api::api::errors::ClientError::Transport(error) => Self::Transport(error),
            dagnet_api::api::errors::ClientError::Rejected(status) => Self::Rejected(status),
            dagnet_api::api::errors::ClientError::Busy { .. } => {
                Self::Rejected(reqwest::StatusCode::SERVICE_UNAVAILABLE)
            }
            refused @ dagnet_api::api::errors::ClientError::Refused { .. } => {
                Self::Unreported(refused.to_string())
            }
        }
    }
}

impl From<OutboxError> for WorkerError {
    fn from(error: OutboxError) -> Self {
        match error {
            OutboxError::Unreported(failure) => Self::Unreported(failure),
            OutboxError::ConflictingChange {
                event_id,
                position,
                content,
            } => Self::ConflictingChange {
                event_id,
                position,
                content,
            },
        }
    }
}
