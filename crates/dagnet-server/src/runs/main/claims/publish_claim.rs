use crate::runs::_helpers::reservations::reserve_nodes;
use crate::runs::main::claims::claim_id::claim_id;
use crate::runs::main::claims::job_group_key::job_group_key;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use uuid::Uuid;

use crate::runs::constants::NODE_WAITS_EVENT;
use crate::runs::constants::NOT_WAITED_FOR_KEY;
use crate::runs::constants::RUN_CLAIMED_EVENT;
use serde_json::json;

use crate::runs::types::{AdmissionRequest, WorkerClaim};
use serde_json::Value;
/// Publish ownership once its slots are reserved, then take its nodes in claim order.
pub async fn publish_claim<C: WorkerClaim, E: serde::Serialize>(
    transaction: ControlTransaction,
    request: C::Request,
    not_waited_for: impl AsyncFnOnce(
        ControlTransaction,
        &C::Request,
    ) -> Result<(ControlTransaction, Vec<E>), ControlError>,
    append_run_event: impl AsyncFn(
        ControlTransaction,
        (Uuid, Uuid),
        &str,
        Value,
    ) -> Result<(ControlTransaction, i64), ControlError>,
) -> Result<(ControlTransaction, C), ControlError> {
    let run_id = request.admission().run_id;
    let (transaction, job_group_key) =
        job_group_key(transaction, request.admission().parent_run_id).await?;
    let claim_id = claim_id(run_id);
    let claim = C::claimed(claim_id, request, job_group_key);
    let now = transaction.now;
    let (transaction, claimed) = query(
        transaction,
        "UPDATE {prefix}runs SET worker_instance=$2, claimed_at=$3, last_heartbeat_at=$3 \
         WHERE run_id=$1 AND worker_instance IS NULL RETURNING run_id",
        vec![
            Parameter::Id(run_id),
            Parameter::Id(claim_id),
            Parameter::Time(now),
        ],
    )
    .await?;
    if claimed.is_empty() {
        return Err(ControlError::Invalid("run is already claimed".into()));
    }
    let (transaction, excluded) = not_waited_for(transaction, claim.request()).await?;
    let mut payload = json!({"claim": claim});
    if !excluded.is_empty() {
        payload[NOT_WAITED_FOR_KEY] = json!(excluded);
    }
    let (transaction, claimed) =
        append_run_event(transaction, (run_id, claim_id), RUN_CLAIMED_EVENT, payload).await?;
    let (transaction, waits) = reserve_nodes(transaction, claim.request(), claimed).await?;
    let (transaction, cursor) = if waits.is_empty() {
        (transaction, claimed)
    } else {
        append_run_event(
            transaction,
            (run_id, Uuid::new_v5(&claim_id, NODE_WAITS_EVENT.as_bytes())),
            NODE_WAITS_EVENT,
            json!({"waits": waits}),
        )
        .await?
    };
    let (transaction, _) = query(
        transaction,
        "UPDATE {prefix}runs SET last_event_storage_id=$1 WHERE run_id=$2",
        vec![Parameter::Integer(cursor), Parameter::Id(run_id)],
    )
    .await?;
    Ok((transaction, claim))
}
