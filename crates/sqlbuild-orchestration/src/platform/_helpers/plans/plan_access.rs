//! A plan read only by the person who asked for it, and whether they may read SQL on every current node. Reading an
//! unfinished plan records that someone is still waiting for it.

use chrono::TimeDelta;
use uuid::Uuid;

use crate::authorization::main::decisions::authorize_listing::authorize_listing;
use crate::credentials::models::{Action, AuditContext, DefaultRole};
use crate::platform::_helpers::plans::plan_members::plans_mut;
use crate::platform::constants::PLAN_READ_RECORD_SECONDS;
use crate::platform::main::work::_read_target_work::read_target_work;
use crate::platform::models::{LocationWork, LocationWorkOutcome, LocationWorkRecord};
use crate::snapshots::main::write_sets::holds_on_current_nodes::holds_on_current_nodes;
use crate::store::errors::ControlError;
use crate::store::main::query::query;
use crate::store::main::{begin::begin, commit::commit};
use crate::store::models::{ControlStore, Parameter, TransactionMode};

/// `read_person_plan`, and whether the reader may read SQL on every current node.
pub(crate) async fn read_person_plan_with_sql(
    store: &ControlStore,
    (context, principal_id): (&AuditContext, Uuid),
    (location_id, target, request_id): (Uuid, &str, Uuid),
) -> Result<Option<(LocationWorkRecord, bool)>, ControlError> {
    let (transaction, context) = authorize_listing(
        begin(store, TransactionMode::Read).await?,
        (context, principal_id),
        (location_id, target),
        DefaultRole::None,
    )
    .await?;
    let (transaction, record) =
        read_target_work(transaction, (location_id, target, request_id)).await?;
    let Some(mut record) = record.filter(|record| {
        record.requested_by == context.actor
            && matches!(record.request_json.work, LocationWork::Plan { .. })
    }) else {
        commit(transaction).await?;
        return Ok(None);
    };
    let (transaction, sql) = holds_on_current_nodes(
        transaction,
        principal_id,
        (Action::ViewSql, location_id, target),
    )
    .await?;
    commit(transaction).await?;
    if record.completed_at.is_none() {
        record_plan_read(store, request_id).await?;
    }
    if !sql {
        without_code_diffs(&mut record);
    }
    Ok(Some((record, sql)))
}

/// Record that the requester read their unfinished plan, at most every `PLAN_READ_RECORD_SECONDS` unless they had left its page, which the read undoes.
async fn record_plan_read(store: &ControlStore, request_id: Uuid) -> Result<(), ControlError> {
    let transaction = begin(store, TransactionMode::Write).await?;
    let now = transaction.now;
    let (transaction, _) = query(
        transaction,
        "UPDATE sqb_location_work SET last_polled_at=$2, left_at=NULL \
         WHERE request_id=$1 AND completed_at IS NULL \
         AND (last_polled_at IS NULL OR last_polled_at<$3 OR left_at IS NOT NULL)",
        vec![
            Parameter::Id(request_id),
            Parameter::Time(now),
            Parameter::Time(now - TimeDelta::seconds(PLAN_READ_RECORD_SECONDS)),
        ],
    )
    .await?;
    commit(transaction).await
}

fn without_code_diffs(record: &mut LocationWorkRecord) {
    let Some(LocationWorkOutcome::Plan { document, .. }) = record
        .result_json
        .as_mut()
        .map(|result| &mut result.outcome)
    else {
        return;
    };
    let sections = [
        ("python_nodes", &["identity_diff"][..]),
        (
            "models",
            &["query_diff", "config_diff", "diff_stats", "config_change"][..],
        ),
    ];
    for plan in plans_mut(document) {
        for (section, keys) in sections {
            let entries = plan
                .get_mut(section)
                .and_then(serde_json::Value::as_array_mut);
            for entry in entries.into_iter().flatten() {
                if let Some(entry) = entry.as_object_mut() {
                    for key in keys {
                        entry.remove(*key);
                    }
                }
            }
        }
    }
}
