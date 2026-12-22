//! Commit the requested phase before the location runs the function, so crashes count as attempts; a last attempt an earlier release recorded in a form that no longer decodes counts as none, with a health problem until a check completes.

use crate::sensors::types::{Evaluation, Sensor};
use uuid::Uuid;

use crate::sensors::_helpers::attempts::defer_sensor;
use crate::sensors::_helpers::attempts::tick_state;
use crate::sensors::_helpers::schedule::{previous_tick, tick_event};
use crate::sensors::main::append_evaluation::append_evaluation;

use crate::scheduler::models::TriggerStatus;
use crate::sensors::models::{
    EventScope, PreviousTick, SensorEvaluationOutcome, SensorEvaluationRequest,
};
use dagnet_control::scheduler::main::check_lease::check_lease;
use dagnet_control::scheduler::models::SchedulerLease;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, LeaseStep, TransactionMode};

/// The tick to run now, if the sensor is due and has an event or polls; `origin` starts the run links events carry.
pub async fn begin_sensor_evaluation<D: Sensor>(
    store: &ControlStore,
    lease: &SchedulerLease,
    (trigger_id, origin): (Uuid, Option<&str>),
) -> Result<Option<Evaluation<D>>, ControlError> {
    let transaction = check_lease(
        begin(store, TransactionMode::Write).await?,
        lease,
        LeaseStep {
            name: "starting a sensor evaluation",
            run_id: None,
        },
    )
    .await?;
    let (transaction, state) = tick_state::<D>(transaction, trigger_id).await?;
    let Some((sensor, cursor, last)) = state else {
        return Ok(None);
    };
    if sensor.status != TriggerStatus::Running {
        return Ok(None);
    }
    let interval = sensor.definition_json.interval();
    let (transaction, previous) =
        previous_tick(transaction, lease, (&sensor, &cursor), (interval, last)).await?;
    let rechecked: bool = matches!(previous, PreviousTick::Recheck);
    match previous {
        PreviousTick::Resume(request) => {
            commit(transaction).await?;
            return Ok(Some(*request));
        }
        PreviousTick::Wait(next) => {
            commit(defer_sensor(transaction, trigger_id, next).await?).await?;
            return Ok(None);
        }
        PreviousTick::Proceed | PreviousTick::Recheck => {}
    }
    let scope = EventScope {
        trigger_id,
        location_id: sensor.location_id,
        target: &sensor.target,
        snapshot_id: sensor.snapshot_id,
        origin,
    };
    let (transaction, found) = tick_event(transaction, scope, (&sensor, &cursor), interval).await?;
    let Some((event, cursor_after)) = found else {
        commit(
            check_lease(
                transaction,
                lease,
                LeaseStep {
                    name: "starting a sensor evaluation",
                    run_id: None,
                },
            )
            .await?,
        )
        .await?;
        return Ok(None);
    };
    let definition_fingerprint = sensor.definition_json.fingerprint()?;
    let request = SensorEvaluationRequest {
        evaluation_id: Uuid::now_v7(),
        trigger_id: sensor.trigger_id,
        sensor: sensor.name,
        location_id: sensor.location_id,
        target: sensor.target,
        snapshot_id: sensor.snapshot_id,
        definition: sensor.definition_json,
        definition_fingerprint,
        cursor,
        event,
        cursor_after,
        epoch: lease.epoch,
        requested_at: transaction.now,
    };
    let transaction =
        append_evaluation(transaction, &request, SensorEvaluationOutcome::Requested).await?;
    let transaction = D::dispatch(transaction, &request, rechecked).await?;
    commit(
        check_lease(
            transaction,
            lease,
            LeaseStep {
                name: "starting a sensor evaluation",
                run_id: None,
            },
        )
        .await?,
    )
    .await?;
    Ok(Some(request))
}
