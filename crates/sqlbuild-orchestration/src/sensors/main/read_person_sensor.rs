//! A person sees a sensor's cursor, recent ticks and run requests only with view on every current node; what the function wrote also needs view.evidence.

use sqlbuild_core::redaction::main::redact_text::redact_text;
use uuid::Uuid;

use crate::authorization::main::decisions::holds_target_in::holds_target_in;
use crate::authorization::models::Action;
use crate::sensors::_helpers::ticks::facts::definition_fingerprint;
use crate::sensors::_helpers::ticks::person_ticks::{projected, shown_cursor};
use crate::sensors::_helpers::ticks::resume::sensor_condition;
use crate::sensors::_helpers::ticks::unreadable::with_requested_runs;
use crate::sensors::models::{
    PersonSensorEvaluation, PersonSensorRunRequest, PersonSensorState, StoredEvaluationEvent,
    StoredRunRequest, StoredSensor,
};
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::access::main::authorize_listing::authorize_listing;
use dagnet_server::api::models::DefaultRole;

use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query_records::query_records;
use dagnet_store::store::models::{ControlStore, ControlTransaction, Parameter, TransactionMode};

/// `None` when no sensor by that ID is in this location and target; authorization runs first either way.
pub async fn read_person_sensor(
    store: &ControlStore,
    (context, credentials): (&AuditContext, Uuid),
    ((location_id, target), (trigger_id, limit)): ((Uuid, &str), (Uuid, u32)),
    default_role: DefaultRole,
) -> Result<Option<PersonSensorState>, ControlError> {
    let (transaction, _) = authorize_listing::<crate::authorization::models::Action>(
        begin(store, TransactionMode::Read).await?,
        (context, credentials),
        (location_id, target),
        default_role,
    )
    .await?;
    let (transaction, evidence) = holds_target_in(
        transaction,
        credentials,
        (Action::ViewEvidence, location_id, target),
        default_role,
    )
    .await?;
    let (transaction, sensors): (_, Vec<StoredSensor>) = query_records(
        transaction,
        "SELECT t.definition_json, t.snapshot_id, s.cursor_json, s.status FROM sqb_triggers t \
         LEFT JOIN sqb_trigger_state s ON s.trigger_id=t.trigger_id \
         WHERE t.trigger_id=$1 AND t.location_id=$2 AND t.target=$3 AND t.kind='sensor'",
        vec![
            Parameter::Id(trigger_id),
            Parameter::Id(location_id),
            Parameter::Text(target.into()),
        ],
    )
    .await?;
    let Some(sensor) = sensors.into_iter().next() else {
        commit(transaction).await?;
        return Ok(None);
    };
    let limit = Parameter::Integer(i64::from(limit.min(1000)));
    let (transaction, requests): (_, Vec<StoredRunRequest>) = query_records(
        transaction,
        "SELECT q.run_key, q.run_id, q.evaluation_id, r.queued_at, r.status FROM sqb_run_requests q \
         JOIN sqb_runs r ON r.run_id=q.run_id WHERE q.trigger_id=$1 \
         ORDER BY r.queued_at DESC, q.run_key LIMIT $2",
        vec![Parameter::Id(trigger_id), limit.clone()],
    )
    .await?;
    let (transaction, evaluations) =
        evaluations(transaction, (trigger_id, limit), (evidence, &requests)).await?;
    let (transaction, (failing, paused)) = sensor_condition(
        transaction,
        (location_id, target),
        (trigger_id, &sensor),
        (credentials, default_role),
    )
    .await?;
    commit(transaction).await?;
    let run_requests: Vec<PersonSensorRunRequest> = requests
        .into_iter()
        .map(|request| PersonSensorRunRequest {
            run_key: if evidence {
                redact_text(&request.run_key)
            } else {
                String::new()
            },
            run_id: request.run_id,
            evaluation_id: request.evaluation_id,
            queued_at: request.queued_at,
            status: request.status,
        })
        .collect();
    Ok(Some(PersonSensorState {
        failing,
        cursor: sensor
            .cursor_json
            .as_ref()
            .map(|cursor| shown_cursor(cursor, evidence)),
        definition_fingerprint: definition_fingerprint(&sensor.definition_json)?,
        evaluations,
        run_requests,
        paused,
    }))
}

/// The newest `limit` ticks, each projected from its recorded phases, with the runs `requests` started for it.
async fn evaluations(
    transaction: ControlTransaction,
    (trigger_id, limit): (Uuid, Parameter),
    (evidence, requests): (bool, &[StoredRunRequest]),
) -> Result<(ControlTransaction, Vec<PersonSensorEvaluation>), ControlError> {
    let (transaction, events): (_, Vec<StoredEvaluationEvent>) = query_records(
        transaction,
        "SELECT evaluation_id, phase, occurred_at, subject_event_id, fact_json FROM sqb_sensor_evaluation_events WHERE trigger_id=$1 \
         AND evaluation_id IN (SELECT evaluation_id FROM sqb_sensor_evaluation_events \
         WHERE trigger_id=$1 AND phase='requested' ORDER BY occurred_at DESC LIMIT $2)",
        vec![Parameter::Id(trigger_id), limit],
    )
    .await?;
    let started: Vec<(Uuid, Uuid)> = requests
        .iter()
        .map(|request| (request.evaluation_id, request.run_id))
        .collect();
    Ok((
        transaction,
        with_requested_runs(projected(events, evidence), &started),
    ))
}
