use crate::declarations::models::PoolSlots;
use crate::runs::main::{file_slot_key::file_slot_key, slot_key::slot_key};
use crate::runs::types::AdmissionRequest;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlTransaction, Parameter};
use dagnet_store::store::types::Row;
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;
/// Write claims never block admission; occupied slots above a lowered limit still count, and group children use a parent's slot one at a time. The target's local database `file` is a slot of one for the whole location, which a group's members also take one at a time. A rerun or retry starts while another run of its job is running.
pub async fn reserve_claims<R: AdmissionRequest>(
    mut transaction: ControlTransaction,
    request: &R,
    caps: &BTreeMap<String, NonZeroU32>,
    file: Option<&str>,
) -> Result<(ControlTransaction, bool), ControlError> {
    let request = request.admission();
    if let Some(job_key) = request.exclusive_job {
        let rows;
        (transaction, rows) = query(
            transaction,
            "SELECT r.run_id FROM {prefix}runs r \
             WHERE r.location_id=$1 AND r.target=$2 AND r.job_key=$3 \
             AND (r.worker_instance IS NOT NULL OR (r.kind='group' AND r.status='running')) LIMIT 1",
            vec![
                Parameter::Id(request.location_id),
                Parameter::Text(request.target.to_owned()),
                Parameter::Text(job_key.to_owned()),
            ],
        )
        .await?;
        if !rows.is_empty() {
            return Ok((transaction, false));
        }
    }
    let mut siblings_hold: BTreeSet<String> = BTreeSet::new();
    if let Some(parent_id) = request.parent_run_id {
        let rows;
        (transaction, rows) = query(
            transaction,
            "SELECT request_json FROM {prefix}runs WHERE parent_run_id=$1 AND run_id<>$2 AND worker_instance IS NOT NULL",
            vec![Parameter::Id(parent_id), Parameter::Id(request.run_id)],
        )
        .await?;
        for row in rows {
            let sibling: R = serde_json::from_value(row["request_json"].clone())
                .map_err(|error| ControlError::Invalid(error.to_string()))?;
            let sibling = sibling.admission();
            siblings_hold.extend(
                sibling
                    .pools
                    .keys()
                    .map(|pool| slot_key(sibling.location_id, sibling.target, pool)),
            );
            siblings_hold.extend(file.map(|file| file_slot_key(sibling.location_id, file)));
        }
    }
    let mut slots: Vec<(String, PoolSlots, Option<&NonZeroU32>)> = request
        .pools
        .iter()
        .map(|(pool, slots)| {
            (
                slot_key(request.location_id, request.target, pool),
                *slots,
                caps.get(pool),
            )
        })
        .collect();
    slots.extend(file.map(|file| {
        let one = NonZeroU32::MIN;
        (
            file_slot_key(request.location_id, file),
            PoolSlots {
                amount: one,
                limit: one,
            },
            None,
        )
    }));
    for (key, slots, cap) in slots {
        if let Some(parent_id) = request.parent_run_id {
            let inherited;
            (transaction, inherited) = query(
                transaction,
                "SELECT slot FROM {prefix}concurrency_slots WHERE group_key=$1 AND run_id=$2",
                vec![Parameter::Text(key.clone()), Parameter::Id(parent_id)],
            )
            .await?;
            if !inherited.is_empty() {
                if siblings_hold.contains(&key) {
                    return Ok((transaction, false));
                }
                continue;
            }
        }
        let occupied;
        (transaction, occupied) = query(
            transaction,
            "SELECT slot FROM {prefix}concurrency_slots WHERE group_key=$1 ORDER BY slot",
            vec![Parameter::Text(key.clone())],
        )
        .await?;
        let Some(free) = free_slots(&occupied, effective_slots(slots, cap)) else {
            return Ok((transaction, false));
        };
        for slot in free {
            let inserted;
            (transaction, inserted) = query(
                transaction,
                "INSERT INTO {prefix}concurrency_slots (group_key, slot, run_id) VALUES ($1,$2,$3) \
                 ON CONFLICT (group_key, slot) DO NOTHING RETURNING slot",
                vec![
                    Parameter::Text(key.clone()),
                    Parameter::Integer(slot),
                    Parameter::Id(request.run_id),
                ],
            )
            .await?;
            if inserted.is_empty() {
                return Ok((transaction, false));
            }
        }
    }
    Ok((transaction, true))
}

/// The run's amount and the pool's limit, lowered to the server's cap; above the cap a run takes the whole pool.
fn effective_slots(slots: PoolSlots, cap: Option<&NonZeroU32>) -> (u32, u32) {
    let limit = cap.map_or(slots.limit, |cap| slots.limit.min(*cap)).get();
    (slots.amount.get().min(limit), limit)
}

/// `amount` slot numbers free below `limit`, or `None` when the pool lacks room; slots above a lowered limit still count.
fn free_slots(occupied: &[Row], (amount, limit): (u32, u32)) -> Option<Vec<i64>> {
    let taken: BTreeSet<i64> = occupied
        .iter()
        .filter_map(|row| row.get("slot").and_then(serde_json::Value::as_i64))
        .collect();
    if taken.len() + amount as usize > limit as usize {
        return None;
    }
    let free: Vec<i64> = (1..=i64::from(limit))
        .filter(|slot| !taken.contains(slot))
        .take(amount as usize)
        .collect();
    (free.len() == amount as usize).then_some(free)
}
