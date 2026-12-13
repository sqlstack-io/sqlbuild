//! Which plans no one is waiting for: the one rule that cancels them and that tells an idle location poll a cancellation is due.

use chrono::{DateTime, TimeDelta, Utc};
use uuid::Uuid;

use crate::platform::constants::{PLAN_LEFT_SECONDS, PLAN_UNREAD_SECONDS};
use crate::store::models::Parameter;

/// The filter on `sqb_location_work w` for unfinished plans, of one location target or every one, that no one has read for `PLAN_UNREAD_SECONDS` at `now`, counting from the request when never read, or whose requester left their page `PLAN_LEFT_SECONDS` ago without reading them since; with its parameters, `$1` on.
pub(crate) fn unread_plans_filter(
    now: DateTime<Utc>,
    scope: Option<(Uuid, &str)>,
) -> (&'static str, Vec<Parameter>) {
    let mut parameters: Vec<Parameter> = vec![
        Parameter::Time(now),
        Parameter::Time(now - TimeDelta::seconds(PLAN_UNREAD_SECONDS)),
        Parameter::Time(now - TimeDelta::seconds(PLAN_LEFT_SECONDS)),
    ];
    let filter: &str = if let Some((location_id, target)) = scope {
        parameters.push(Parameter::Id(location_id));
        parameters.push(Parameter::Text(target.to_owned()));
        "w.completed_at IS NULL AND w.expires_at>$1 AND w.request_json->'work'->>'kind'='plan' \
         AND (COALESCE(w.last_polled_at, w.requested_at)<$2 OR w.left_at<$3) \
         AND w.location_id=$4 AND w.target=$5"
    } else {
        "w.completed_at IS NULL AND w.expires_at>$1 AND w.request_json->'work'->>'kind'='plan' \
         AND (COALESCE(w.last_polled_at, w.requested_at)<$2 OR w.left_at<$3)"
    };
    (filter, parameters)
}
