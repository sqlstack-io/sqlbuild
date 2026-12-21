//! Sensor ticks as a person reads them, projected from their recorded phases, for one sensor's history or each sensor's newest.

use std::collections::BTreeMap;

use sqlbuild_core::redaction::main::redact_text::redact_text;
use uuid::Uuid;

use crate::sensors::_helpers::ticks::unreadable::with_unreadable;
use crate::sensors::constants::{TICK_HANDLED, TICK_RUNNING, TICK_SKIPPED, TICK_STARTED};
use crate::sensors::models::{
    PersonSensorCursor, PersonSensorEvaluation, SensorEvent, StoredEvaluationEvent,
};
use crate::sensors::types::SensorEvaluationFact;
use dagnet_server::sensors::models::{SensorCursor, SensorEvaluationOutcome};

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
