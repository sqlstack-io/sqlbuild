//! Sensor ticks as a person reads them, projected from their recorded phases, for one sensor's history or each sensor's newest.

use std::collections::BTreeMap;

use serde::Deserialize;
use sqlbuild_core::redaction::main::redact_text::redact_text;
use uuid::Uuid;

use crate::sensors::_helpers::ticks::unreadable::{with_requested_runs, with_unreadable};
use crate::sensors::constants::{TICK_HANDLED, TICK_RUNNING, TICK_SKIPPED, TICK_STARTED};
use crate::sensors::models::{
    PersonSensorCursor, PersonSensorEvaluation, SensorCursor, SensorEvaluationFact,
    SensorEvaluationOutcome, SensorEvent, StoredEvaluationEvent,
};
use crate::store::errors::ControlError;
use crate::store::main::query_records::query_records;
use crate::store::models::{ControlTransaction, Parameter};

/// Each current sensor's newest tick in the target, as its own history lists it first; three statements however many sensors the target has.
pub(crate) async fn newest_ticks_in(
    transaction: ControlTransaction,
    (location_id, target): (Uuid, &str),
    evidence: bool,
) -> Result<(ControlTransaction, BTreeMap<Uuid, PersonSensorEvaluation>), ControlError> {
    // The newest requested tick of each current sensor, found through the evaluation-history index.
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
            // Joined on the trigger, the requests' primary-key prefix, so only these sensors' requests are read.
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
    let ticks = with_requested_runs(projected(events, evidence), &requests)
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

/// Ticks projected from their recorded phases, newest first; one that no longer decodes loses only its own details.
pub(crate) fn projected(
    events: Vec<StoredEvaluationEvent>,
    evidence: bool,
) -> Vec<PersonSensorEvaluation> {
    let mut checks: BTreeMap<Uuid, PersonSensorEvaluation> = BTreeMap::new();
    let mut unreadable: Vec<StoredEvaluationEvent> = Vec::new();
    for event in events {
        let Ok(fact) = serde_json::from_value::<SensorEvaluationFact>(event.fact_json.clone())
        else {
            unreadable.push(event);
            continue;
        };
        let request = &fact.request;
        let check = checks
            .entry(request.evaluation_id)
            .or_insert_with(|| PersonSensorEvaluation {
                evaluation_id: request.evaluation_id,
                phase: SensorEvaluationOutcome::Requested.phase().into(),
                outcome: TICK_RUNNING.into(),
                requested_at: request.requested_at,
                finished_at: None,
                cursor_before: shown_cursor(&request.cursor, evidence),
                cursor_after: None,
                event_id: request.event.as_ref().map(|event| event.id().to_owned()),
                event_summary: request.event.as_ref().map(SensorEvent::summary),
                run_ids: Vec::new(),
                skip_reason: None,
                failure_code: None,
                error: None,
                skipped_for: Vec::new(),
                abandoned_because: None,
                skipped_by: None,
                unreadable: None,
                definition_fingerprint: request.definition_fingerprint.clone(),
            });
        let outcome = fact.outcome;
        if outcome == SensorEvaluationOutcome::Requested {
            continue;
        }
        check.phase = outcome.phase().into();
        check.outcome = outcome.phase().into();
        check.finished_at = Some(event.occurred_at);
        match outcome {
            SensorEvaluationOutcome::Completed {
                cursor,
                run_ids,
                skipped,
                skip_reason,
                skipped_by,
            } => {
                check.skipped_by = skipped_by;
                check.cursor_after = Some(shown_cursor(&cursor, evidence));
                check.outcome = if !run_ids.is_empty() || !skipped.is_empty() {
                    TICK_STARTED
                } else if skip_reason.is_some() {
                    TICK_SKIPPED
                } else {
                    TICK_HANDLED
                }
                .into();
                check.run_ids = run_ids;
                check.skipped_for = skipped.iter().map(|skip| skip.active_run_id).collect();
                check.skip_reason = skip_reason
                    .filter(|_| evidence)
                    .map(|reason| redact_text(&reason));
            }
            SensorEvaluationOutcome::Failed { code, error } => {
                check.failure_code = Some(code);
                check.error = error.filter(|_| evidence).map(|error| redact_text(&error));
            }
            SensorEvaluationOutcome::Abandoned { reason } => {
                check.abandoned_because = Some(reason);
            }
            _ => {}
        }
    }
    with_unreadable(checks, unreadable)
}

/// A custom value is what the sensor computed from data it read, so it shows only with view.evidence.
pub(crate) fn shown_cursor(cursor: &SensorCursor, evidence: bool) -> PersonSensorCursor {
    PersonSensorCursor {
        event_storage_id: cursor.event_storage_id,
        custom: cursor
            .custom
            .as_deref()
            .filter(|_| evidence)
            .map(redact_text),
    }
}
