/// Event, optional episode identity and the time the incident began.
pub type Observation<Event, Episode> = (
    Event,
    Option<Episode>,
    Option<chrono::DateTime<chrono::Utc>>,
);
