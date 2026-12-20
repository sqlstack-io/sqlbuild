//! What an outbox needs of the changes it queues.

use uuid::Uuid;

/// A change an outbox queues: the event ID the server stores it once under, and its content, which a retry under the same ID must repeat.
pub trait OutboxChange: Clone {
    fn event_id(&self) -> Uuid;
    fn content(&self) -> String;
}
