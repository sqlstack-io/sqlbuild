//! What each group member read without waiting for when it started, from its claim rather than stored again.

use std::collections::BTreeMap;

use uuid::Uuid;

use crate::run_core::group_outcomes::models::NotWaitedFor;
use crate::run_core::runs::types::{RunRecordFields, SchedulerEvent};
use dagnet_server::runs::constants::NOT_WAITED_FOR_KEY;
use dagnet_server::runs::constants::RUN_CLAIMED_EVENT;

/// Set `not_waited_for` on each claimed group member from its claim event among `events`; one that recorded none, or that this release can't read, keeps an empty list, so it never fails the listing.
pub(crate) fn started_exclusions<R: RunRecordFields>(runs: &mut [R], events: &[SchedulerEvent]) {
    let claims: BTreeMap<Uuid, &serde_json::Value> = events
        .iter()
        .filter(|(event_type, _, _)| event_type == RUN_CLAIMED_EVENT)
        .map(|(_, run_id, payload)| (*run_id, payload))
        .collect();
    for run in runs.iter_mut().filter(|run| run.parent_run_id().is_some()) {
        let Some(payload) = claims.get(&run.run_id()) else {
            continue;
        };
        let Ok(facts) =
            serde_json::from_value::<Vec<NotWaitedFor>>(payload[NOT_WAITED_FOR_KEY].clone())
        else {
            continue;
        };
        run.set_not_waited_for(facts);
    }
}
