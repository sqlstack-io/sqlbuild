pub(crate) type StoredLocationWork = dagnet_server::platform::models::StoredLocationWork<
    crate::platform::models::LocationWorkRecord,
>;

pub type PlatformEvent = dagnet_server::events::models::PlatformEvent<
    crate::platform::models::LocationState,
    crate::platform::models::RunFailureEvent,
>;
pub type PersonPlatformEvent = dagnet_server::events::models::PersonPlatformEvent<PlatformEvent>;
pub type PersonPlatformEventPage =
    dagnet_server::events::models::PersonPlatformEventPage<PersonPlatformEvent>;
pub type PlatformEventEnvelope =
    dagnet_server::events::models::PlatformEventEnvelope<PlatformEvent>;
pub type PlatformEventPayload = dagnet_server::events::models::PlatformEventPayload<PlatformEvent>;

/// When a paged retention deletion's horizon falls, given the pass's clock and the configured server request retention.
pub(crate) type RetentionHorizon = fn(
    chrono::DateTime<chrono::Utc>,
    crate::health::models::ServerRequestRetention,
) -> chrono::DateTime<chrono::Utc>;
