use crate::recall::_helpers::stand_in::Header;

pub(crate) struct StandInTestCase {
    pub(crate) description: &'static str,
    /// Whether the copied pages held the invocation's own header.
    pub(crate) header: bool,
    /// Heartbeats the copied pages held, as (beat_at, stale_at, command), in seconds after the run ended.
    pub(crate) heartbeats: Vec<(i64, i64, Option<&'static str>)>,
    /// Seconds after the run ended that the copy decides.
    pub(crate) decided_after: i64,
    pub(crate) expected_header: Header,
}
