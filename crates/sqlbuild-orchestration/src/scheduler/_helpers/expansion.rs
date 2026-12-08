//! Find the newest due occurrence without expanding the history before it.

use std::ops::Bound::{Included, Unbounded};

use chrono::{DateTime, Utc};

use crate::declarations::models::{Schedule, TriggerDefinition};
use crate::scheduler::constants::MISSED_COUNT_LIMIT;
use crate::scheduler::main::_previous_cron_time::previous_cron_time;
use crate::scheduler::main::_next_cron_time::next_cron_time;
use crate::scheduler::main::next_schedule_time::next_schedule_time;
use crate::scheduler::main::parse_cron::parse_cron;
use crate::scheduler::models::MissedTimes;
use crate::store::errors::ControlError;

/// The newest occurrence at or before `now`.
pub(crate) fn latest_occurrence(
    trigger: &TriggerDefinition,
    now: DateTime<Utc>,
) -> Result<Option<DateTime<Utc>>, ControlError> {
    match &trigger.schedule {
        Schedule::Cron {
            expression,
            timezone,
        } => previous_cron_time(&parse_cron(expression, timezone)?, now).map(Some),
        Schedule::Calendar { times, .. } => {
            Ok(times.range((Unbounded, Included(now))).next_back().copied())
        }
    }
}

/// The due times after `after` and before `latest` that a catch-up tick at `latest` folds in, or none when
/// `latest` is the only one due. A calendar counts its times; a cron schedule steps through each, up to
/// `MISSED_COUNT_LIMIT`.
pub(crate) fn missed_times(
    trigger: &TriggerDefinition,
    after: DateTime<Utc>,
    latest: DateTime<Utc>,
) -> Result<Option<MissedTimes>, ControlError> {
    let Some(first) = next_schedule_time(&trigger.schedule, after)?.filter(|time| *time < latest)
    else {
        return Ok(None);
    };
    let before = latest
        .checked_sub_signed(chrono::TimeDelta::microseconds(1))
        .ok_or_else(|| ControlError::Invalid("due time is out of range".into()))?;
    let last = latest_occurrence(trigger, before)?.unwrap_or(first);
    let earlier = match &trigger.schedule {
        Schedule::Calendar { times, .. } => times.range((Included(first), Included(last))).count(),
        Schedule::Cron {
            expression,
            timezone,
        } => {
            let schedule = parse_cron(expression, timezone)?;
            let mut counted = 1;
            let mut cursor = first;
            while cursor < last && counted < MISSED_COUNT_LIMIT {
                cursor = next_cron_time(&schedule, cursor)?;
                counted += 1;
            }
            counted
        }
    };
    Ok(Some(MissedTimes {
        count: i64::try_from(earlier).unwrap_or(i64::MAX).saturating_add(1),
        first,
        last,
    }))
}
