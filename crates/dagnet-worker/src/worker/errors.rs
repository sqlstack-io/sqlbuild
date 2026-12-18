//! Why an outbox refused a change.

#[derive(Debug, thiserror::Error)]
pub enum OutboxError {
    /// The server refused the queued changes or stayed unreachable past the grace period, so sending stopped.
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
