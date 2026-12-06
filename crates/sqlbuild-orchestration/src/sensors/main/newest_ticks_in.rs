//! Each current sensor's newest tick in a target, as the triggers list shows it.

use std::collections::BTreeMap;

use serde::Deserialize;
use uuid::Uuid;

use crate::sensors::_helpers::ticks::person_ticks::projected;
use crate::sensors::_helpers::ticks::unreadable::with_requested_runs;
use crate::sensors::models::{PersonSensorEvaluation, StoredEvaluationEvent};
use crate::store::errors::ControlError;
use crate::store::main::query_records::query_records;
use crate::store::models::{ControlTransaction, Parameter};

/// Each current sensor's newest tick in the target, as its own history lists it first; three statements however many
/// sensors the target has, each reading only those sensors' rows through their primary-key prefix.
pub async fn newest_ticks_in(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    evidence: bool,
) -> Result<(ControlTransaction, BTreeMap<Uuid, PersonSensorEvaluation>), ControlError> {
    /// The newest requested tick of each current sensor, found through the evaluation-history index.
    const NEWEST: &str = "SELECT t.trigger_id, (SELECT x.evaluation_id FROM sqb_sensor_evaluation_events x \
         WHERE x.trigger_id=t.trigger_id AND x.phase='requested' ORDER BY x.occurred_at DESC LIMIT 1) AS evaluation_id \
         FROM sqb_triggers t WHERE t.location_id=$1 AND t.target=$2 AND t.kind='sensor' AND t.removed_in_snapshot_id IS NULL";
    let scope = || vec![Parameter::Id(location_id), Parameter::Text(target.into())];
    let (transaction, newest): (_, Vec<NewestTick>) =
        query_records(transaction, NEWEST, scope()).await?;
    let (transaction, events): (_, Vec<StoredEvaluationEvent>) = query_records(
        transaction,
        &format!(
            "SELECT evaluation_id, phase, occurred_at, subject_event_id, fact_json FROM sqb_sensor_evaluation_events \
             WHERE evaluation_id IN (SELECT evaluation_id FROM ({NEWEST}) newest)"
        ),
        scope(),
    )
    .await?;
    let (transaction, requests): (_, Vec<NewestRunRequest>) = query_records(
        transaction,
        &format!(
            "SELECT q.run_id, q.evaluation_id FROM ({NEWEST}) newest \
             JOIN sqb_run_requests q ON q.trigger_id=newest.trigger_id AND q.evaluation_id=newest.evaluation_id"
        ),
        scope(),
    )
    .await?;
    let requests: Vec<(Uuid, Uuid)> = requests
        .into_iter()
        .map(|request| (request.evaluation_id, request.run_id))
        .collect();
    let sensor: BTreeMap<Uuid, Uuid> = newest
        .into_iter()
        .filter_map(|tick| Some((tick.evaluation_id?, tick.trigger_id)))
        .collect();
    let ticks: BTreeMap<Uuid, PersonSensorEvaluation> = with_requested_runs(projected(events, evidence), &requests)
        .into_iter()
        .filter_map(|tick| Some((*sensor.get(&tick.evaluation_id)?, tick)))
        .collect();
    Ok((transaction, ticks))
}

#[derive(Debug, Deserialize)]
struct NewestTick {
    trigger_id: Uuid,
    evaluation_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
struct NewestRunRequest {
    run_id: Uuid,
    evaluation_id: Uuid,
}
