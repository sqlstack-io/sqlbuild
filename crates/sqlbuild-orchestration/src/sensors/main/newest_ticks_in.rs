//! Each current sensor's newest tick in a target, as the triggers list shows it.

use std::collections::BTreeMap;

use uuid::Uuid;

use crate::sensors::_helpers::ticks::person_ticks::projected;
use crate::sensors::_helpers::ticks::unreadable::with_requested_runs;
use crate::sensors::models::{NewestRunRequest, NewestTickEvent, PersonSensorEvaluation};
use crate::store::errors::ControlError;
use crate::store::main::query_records::query_records;
use crate::store::models::{ControlTransaction, Parameter};

/// The newest requested tick of each current sensor, found through the evaluation-history index.
const NEWEST: &str = "SELECT t.trigger_id, (SELECT x.evaluation_id FROM sqb_sensor_evaluation_events x \
     WHERE x.trigger_id=t.trigger_id AND x.phase='requested' ORDER BY x.occurred_at DESC LIMIT 1) AS evaluation_id \
     FROM sqb_triggers t WHERE t.location_id=$1 AND t.target=$2 AND t.kind='sensor' AND t.removed_in_snapshot_id IS NULL";

/// Each current sensor's newest tick without its evidence, in one statement; a second reads run requests only for an unreadable one.
pub(crate) async fn newest_ticks_in(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
) -> Result<(ControlTransaction, BTreeMap<Uuid, PersonSensorEvaluation>), ControlError> {
    let scope = || vec![Parameter::Id(location_id), Parameter::Text(target.into())];
    let (transaction, events): (_, Vec<NewestTickEvent>) = query_records(
        transaction,
        &format!(
            "SELECT trigger_id, evaluation_id, phase, occurred_at, subject_event_id, fact_json \
             FROM sqb_sensor_evaluation_events WHERE evaluation_id IN (SELECT evaluation_id FROM ({NEWEST}) newest)"
        ),
        scope(),
    )
    .await?;
    let sensor: BTreeMap<Uuid, Uuid> = events
        .iter()
        .map(|row| (row.event.evaluation_id, row.trigger_id))
        .collect();
    let ticks: Vec<PersonSensorEvaluation> =
        projected(events.into_iter().map(|row| row.event).collect(), false);
    let (transaction, requests): (_, Vec<NewestRunRequest>) = if ticks
        .iter()
        .any(|tick| tick.unreadable.is_some())
    {
        query_records(
                transaction,
                &format!(
                    "SELECT q.run_id, q.evaluation_id FROM ({NEWEST}) newest \
                     JOIN sqb_run_requests q ON q.trigger_id=newest.trigger_id AND q.evaluation_id=newest.evaluation_id"
                ),
                scope(),
            )
            .await?
    } else {
        (transaction, Vec::new())
    };
    let requests: Vec<(Uuid, Uuid)> = requests
        .into_iter()
        .map(|request| (request.evaluation_id, request.run_id))
        .collect();
    let newest: BTreeMap<Uuid, PersonSensorEvaluation> = with_requested_runs(ticks, &requests)
        .into_iter()
        .filter_map(|tick| Some((*sensor.get(&tick.evaluation_id)?, tick)))
        .collect();
    Ok((transaction, newest))
}
