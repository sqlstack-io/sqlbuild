pub(super) struct WorkRefusalsTestCase {
    pub(super) description: &'static str,
    /// One work request a second: refused for a reason, or accepted, as the location loop counts them.
    pub(super) requests: &'static [WorkRequestStep],
    /// Per request: `Some(0)` for a logged refusal, `Some(seconds)` for a logged recovery after that long, `None` when nothing is logged.
    pub(super) expected_logs: &'static [Option<u64>],
}

/// One work request as the location loop counts it, at the instant it was answered.
pub(super) type WorkRequestStep =
    fn(&mut crate::location::models::WorkRefusals, tokio::time::Instant) -> Option<u64>;

pub(super) struct LookupFailuresTestCase {
    pub(super) description: &'static str,
    /// Each lookup: `failed` or `answered`, as the location loop calls them.
    pub(super) lookups: &'static [fn(&mut crate::location::models::GenerationLookups) -> bool],
    pub(super) expected_reports: &'static [bool],
}
