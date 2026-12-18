//! What one location work poll asks the claim query for: the scope it takes and the plans it leaves to the session's other plan slots.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::platform::constants::HELD_PLAN_LIMIT;
use crate::platform::models::{LocationWorkPoll, LocationWorkScope};
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::Parameter;

/// The claim query's filter on held plans and its parameters, in placeholder order; a poll holding more plans than a location runs is refused.
pub(crate) fn poll_parameters(
    location_id: Uuid,
    poll: &LocationWorkPoll,
    now: DateTime<Utc>,
) -> Result<(String, Vec<Parameter>), ControlError> {
    if poll.held.len() > HELD_PLAN_LIMIT {
        return Err(ControlError::Invalid(format!(
            "a poll may hold at most {HELD_PLAN_LIMIT} plans"
        )));
    }
    let scope: &str = match poll.scope {
        LocationWorkScope::All => "all",
        LocationWorkScope::Work => "work",
        LocationWorkScope::Plans => "plans",
        LocationWorkScope::RepublishOnly => "republish_only",
    };
    let held: String = if poll.held.is_empty() {
        String::new()
    } else {
        format!(
            " AND w.request_id NOT IN ({})",
            Parameter::placeholders(6..=5 + poll.held.len())
        )
    };
    let mut parameters: Vec<Parameter> = vec![
        Parameter::Id(location_id),
        Parameter::Text(poll.target.clone()),
        Parameter::Time(now),
        Parameter::Id(poll.session_id),
        Parameter::Text(scope.to_owned()),
    ];
    parameters.extend(poll.held.iter().copied().map(Parameter::Id));
    Ok((held, parameters))
}
