//! Live problem queries, with the watchdog's thresholds; callers decide who may see each target's.

use chrono::{DateTime, TimeDelta, Utc};
use uuid::Uuid;

use crate::platform::_helpers::health::failing_locations::failing_locations;
use crate::platform::_helpers::health::failing_sinks::{failing_sinks, sink_reports};
use crate::platform::_helpers::health::recall_backlogs::{recall_backlogs, recall_losses};
use crate::platform::constants::LOCATION_SILENCE_SECONDS;
use dagnet_server::acknowledgements::main::skipped_events::skipped_events;
use dagnet_server::api::main::machine::refused_targets::refused_targets;
use dagnet_server::events::main::recent_servers::recent_servers;
use dagnet_server::health::main::{calendar_low::calendar_low, overdue_before::overdue_before};
use std::collections::BTreeSet;

use crate::platform::models::{
    DroppedCalendarTimes, LocationFact, LowCalendar, OverdueTick, ProblemScan, ProblemTarget,
    RecheckedSensor, RunningSchedule, ScopedProblems, SkippedTrigger, TriggerProblems,
};
use crate::platform::types::PlatformEvent;
use crate::runs::models::RunLogRetention;
use dagnet_server::scheduler::models::PublishedTrigger;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::decode_row::decode_row;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, ControlTransaction, Parameter, TransactionMode};
use dagnet_store::store::types::Row;

pub(crate) async fn scan_problems(
    store: &ControlStore,
    retention: RunLogRetention,
) -> Result<ProblemScan, ControlError> {
    let transaction = begin(store, TransactionMode::Read).await?;
    let now = transaction.now;
    let (transaction, leases) = query(
        transaction,
        "SELECT holder, epoch, expires_at FROM sqb_scheduler_lease WHERE name='scheduler'",
        vec![],
    )
    .await?;
    let (transaction, locations) = query(
        transaction,
        "SELECT i.location_id, l.name AS location_name, i.target, MAX(i.last_seen_at) AS last_seen_at \
         FROM sqb_location_instances i JOIN sqb_locations l ON l.location_id=i.location_id \
         WHERE l.archived_at IS NULL GROUP BY i.location_id,l.name,i.target \
         HAVING MAX(i.last_seen_at)<$1 ORDER BY i.location_id,i.target",
        vec![Parameter::Time(now - TimeDelta::seconds(LOCATION_SILENCE_SECONDS))],
    )
    .await?;
    let (transaction, servers) = recent_servers::<
        crate::platform::models::LocationState,
        crate::platform::models::RunFailureEvent,
    >(transaction)
    .await?;
    let (transaction, failing) = failing_locations(transaction).await?;
    let (transaction, scoped) = location_problems(transaction, None, retention).await?;
    commit(transaction).await?;
    Ok(ProblemScan {
        low_calendars: scoped.low_calendars,
        skipped_triggers: scoped.triggers.skipped,
        rechecked_sensors: scoped.triggers.rechecked,
        dropped_calendar_times: scoped.triggers.dropped,
        skipped_events: scoped.skipped_events,
        now,
        lease: leases.into_iter().next().map(decode_row).transpose()?,
        servers,
        broken: locations
            .into_iter()
            .map(|row| decode_row(tiered(row, LocationFact::NotCheckingIn)))
            .collect::<Result<_, _>>()?,
        failing: failing.locations,
        failing_syncs: failing.syncs,
        stalled_syncs: failing.stalled,
        failing_sinks: scoped.sinks,
        recall_backlogs: scoped.recall_backlogs,
        recall_losses: scoped.recall_losses,
        late_targets: scoped.late_targets,
    })
}

/// The open problems of `scope`'s target, or every target's, besides its state and sync, such as late schedules.
pub(crate) async fn location_problems(
    transaction: ControlTransaction,
    scope: Option<(Uuid, &str)>,
    retention: RunLogRetention,
) -> Result<(ControlTransaction, ScopedProblems), ControlError> {
    let now = transaction.now;
    let within = |location_id: Uuid, target: &str| {
        scope.is_none_or(|(scoped, scoped_target)| scoped == location_id && scoped_target == target)
    };
    let (transaction, late_targets) = query(
        transaction,
        "SELECT DISTINCT t.location_id, t.target FROM sqb_triggers t \
         JOIN sqb_trigger_state s ON s.trigger_id=t.trigger_id \
         JOIN sqb_locations l ON l.location_id=t.location_id \
         WHERE t.kind='schedule' AND s.status='running' AND t.removed_in_snapshot_id IS NULL \
         AND l.archived_at IS NULL AND s.next_due_at<$1",
        vec![Parameter::Time(overdue_before(now))],
    )
    .await?;
    let (transaction, schedules) = query(
        transaction,
        "SELECT t.trigger_id, t.name, t.location_id, l.name AS location_name, t.target, t.definition_json \
         FROM sqb_triggers t JOIN sqb_trigger_state s ON s.trigger_id=t.trigger_id \
         JOIN sqb_locations l ON l.location_id=t.location_id \
         WHERE t.kind='schedule' AND s.status='running' AND t.removed_in_snapshot_id IS NULL \
         AND l.archived_at IS NULL ORDER BY l.name, t.target, t.name",
        vec![],
    )
    .await?;
    let (transaction, refused) = refused_targets(transaction).await?;
    let (transaction, triggers) = trigger_problems(transaction).await?;
    let (transaction, sinks) = sink_reports(transaction).await?;
    let (transaction, backlogs) = recall_backlogs(transaction, retention).await?;
    let (transaction, losses) = recall_losses(transaction).await?;
    let (transaction, skipped) =
        skipped_events::<crate::authorization::models::Action>(transaction).await?;
    let schedules: Vec<RunningSchedule> = schedules
        .into_iter()
        .map(decode_row)
        .collect::<Result<_, _>>()?;
    let low_calendars: Vec<LowCalendar> = schedules
        .into_iter()
        .filter(|schedule| within(schedule.location_id, &schedule.target))
        .filter_map(|schedule| {
            let (refresh_at, horizon_end) = calendar_low(&schedule.definition_json.schedule, now)?;
            Some(LowCalendar {
                trigger_id: schedule.trigger_id,
                name: schedule.name,
                location_id: schedule.location_id,
                location_name: schedule.location_name,
                target: schedule.target,
                refresh_at,
                horizon_end,
                tier: LocationFact::CalendarLow.problem_tier(),
            })
        })
        .collect();
    let problems = ScopedProblems {
        late_targets: problem_targets(late_targets, within)?,
        refused_targets: problem_targets(refused, within)?,
        low_calendars,
        triggers: TriggerProblems {
            skipped: triggers
                .skipped
                .into_iter()
                .filter(|trigger| within(trigger.location_id, &trigger.target))
                .collect(),
            rechecked: triggers
                .rechecked
                .into_iter()
                .filter(|sensor| within(sensor.location_id, &sensor.target))
                .collect(),
            dropped: triggers
                .dropped
                .into_iter()
                .filter(|calendar| within(calendar.location_id, &calendar.target))
                .collect(),
        },
        sinks: failing_sinks(&sinks)
            .into_iter()
            .filter(|sink| within(sink.location_id, &sink.target))
            .collect(),
        recall_backlogs: backlogs
            .into_iter()
            .filter(|backlog| within(backlog.location_id, &backlog.target))
            .collect(),
        recall_losses: losses
            .into_iter()
            .filter(|loss| within(loss.location_id, &loss.target))
            .collect(),
        skipped_events: skipped
            .into_iter()
            .filter(|event| {
                scope.is_none()
                    || event
                        .location_id
                        .zip(event.target.as_deref())
                        .is_some_and(|(location_id, target)| within(location_id, target))
            })
            .collect(),
    };
    Ok((transaction, problems))
}

/// The distinct targets of `rows` within the scope.
fn problem_targets(
    rows: Vec<Row>,
    within: impl Fn(Uuid, &str) -> bool,
) -> Result<BTreeSet<(Uuid, String)>, ControlError> {
    Ok(rows
        .into_iter()
        .map(|row| {
            let target: ProblemTarget = decode_row(row)?;
            Ok((target.location_id, target.target))
        })
        .collect::<Result<BTreeSet<_>, ControlError>>()?
        .into_iter()
        .filter(|(location_id, target)| within(*location_id, target))
        .collect())
}

/// `row` with the tier of an open problem of kind `fact`, which the server decides in one place.
fn tiered(mut row: Row, fact: LocationFact) -> Row {
    row.insert("tier".to_owned(), serde_json::json!(fact.problem_tier()));
    row
}

/// Each trigger's live problems, all for the snapshot it is still published in: skipped until the location publishes again or, for a sensor, a later check completes; a sensor's re-check from scratch until it or a later check completes; and dropped calendar times until the next successful tick.
async fn trigger_problems(
    transaction: ControlTransaction,
) -> Result<(ControlTransaction, TriggerProblems), ControlError> {
    let (transaction, events) = dagnet_server::scheduler::main::open_triggers::open_triggers::<
        crate::platform::models::LocationState,
        crate::platform::models::RunFailureEvent,
    >(transaction)
    .await?;
    let mut problems: TriggerProblems = TriggerProblems::default();
    for (envelope, trigger) in events {
        let PublishedTrigger {
            trigger_id,
            name,
            location_id,
            location_name,
            target,
            ..
        } = trigger;
        let at = envelope.occurred_at;
        match envelope.payload.platform {
            PlatformEvent::TriggerSkipped { reason, .. } => problems.skipped.push(SkippedTrigger {
                trigger_id,
                name,
                location_id,
                location_name,
                target,
                skipped_at: at,
                reason,
                tier: LocationFact::TriggerSkipped.problem_tier(),
            }),
            PlatformEvent::SensorRechecked { .. } => problems.rechecked.push(RecheckedSensor {
                trigger_id,
                name,
                location_id,
                location_name,
                target,
                rechecked_at: at,
                tier: LocationFact::SensorRechecked.problem_tier(),
            }),
            PlatformEvent::CalendarTimesDropped { times, .. } => {
                problems.dropped.push(DroppedCalendarTimes {
                    trigger_id,
                    name,
                    location_id,
                    location_name,
                    target,
                    dropped_at: at,
                    times,
                    tier: LocationFact::CalendarTimesDropped.problem_tier(),
                });
            }
            _ => {}
        }
    }
    Ok((transaction, problems))
}

/// At most 100 late ticks per target, oldest first.
pub(crate) async fn late_ticks(
    store: &ControlStore,
    targets: impl IntoIterator<Item = &(Uuid, String)>,
    now: DateTime<Utc>,
) -> Result<Vec<OverdueTick>, ControlError> {
    let mut overdue: Vec<OverdueTick> = Vec::new();
    let mut transaction = begin(store, TransactionMode::Read).await?;
    for (location_id, target) in targets {
        let (next, ticks) = query(
            transaction,
            "SELECT t.trigger_id, t.name, t.location_id, l.name AS location_name, t.target, \
             s.next_due_at AS scheduled_for FROM sqb_triggers t \
             JOIN sqb_trigger_state s ON s.trigger_id=t.trigger_id \
             JOIN sqb_locations l ON l.location_id=t.location_id WHERE t.location_id=$1 AND t.target=$2 \
             AND t.kind='schedule' AND s.status='running' AND t.removed_in_snapshot_id IS NULL \
             AND s.next_due_at<$3 ORDER BY s.next_due_at, t.name LIMIT 100",
            vec![
                Parameter::Id(*location_id),
                Parameter::Text(target.clone()),
                Parameter::Time(overdue_before(now)),
            ],
        )
        .await?;
        transaction = next;
        overdue.extend(
            ticks
                .into_iter()
                .map(|row| decode_row(tiered(row, LocationFact::ScheduleOverdue)))
                .collect::<Result<Vec<OverdueTick>, _>>()?,
        );
    }
    commit(transaction).await?;
    Ok(overdue)
}
