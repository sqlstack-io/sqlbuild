/// A lookup that failed, as the location loop counts it; true when it is the one to report.
pub(crate) fn failed(lookups: &mut crate::location::models::GenerationLookups) -> bool {
    lookups.failed()
}

/// A lookup the server answered with generation 4; never reported.
pub(crate) fn answered(lookups: &mut crate::location::models::GenerationLookups) -> bool {
    lookups.answered(4);
    false
}

/// A work request refused for not being registered, at `now`; `Some(0)` when the location logs it.
pub(crate) fn refused_unregistered(
    refusals: &mut crate::location::models::WorkRefusals,
    now: tokio::time::Instant,
) -> Option<u64> {
    refusals
        .failed("400 unregistered_instance", now)
        .then_some(0)
}

/// A work request the server couldn't take while busy, at `now`; `Some(0)` when the location logs it.
pub(crate) fn refused_busy(
    refusals: &mut crate::location::models::WorkRefusals,
    now: tokio::time::Instant,
) -> Option<u64> {
    refusals.failed("503 busy", now).then_some(0)
}

/// A work request the server answered at `now`; the seconds the failures before it lasted, when it ends a streak.
pub(crate) fn accepted_work(
    refusals: &mut crate::location::models::WorkRefusals,
    now: tokio::time::Instant,
) -> Option<u64> {
    refusals.accepted(now).map(|lasted| lasted.as_secs())
}
