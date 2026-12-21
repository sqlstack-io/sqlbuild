//! A plan read only by the person who asked for it, and whether they may read SQL on every current node.

use chrono::TimeDelta;
use uuid::Uuid;

use crate::authorization::models::Action;
use crate::platform::_helpers::location::work_stall::fence_stall;
use crate::platform::_helpers::plans::plan_members::plans_mut;
use crate::platform::constants::PLAN_READ_RECORD_SECONDS;
use crate::platform::main::work::_read_target_work::read_target_work;
use crate::platform::models::{LocationWork, LocationWorkOutcome, LocationWorkRecord};
use crate::snapshots::main::write_sets::holds_on_current_nodes::holds_on_current_nodes;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::access::main::authorize_listing::authorize_listing;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::main::query::query;
use dagnet_store::store::models::{ControlStore, Parameter, TransactionMode};

/// An unfinished plan whose read is not recorded in the last `PLAN_READ_RECORD_SECONDS`, or whose requester had left its page, which a read undoes.
const UNRECORDED_READ: &str = "request_id=$1 AND completed_at IS NULL \
     AND (last_polled_at IS NULL OR last_polled_at<$2 OR left_at IS NOT NULL)";

/// `read_person_plan`, and whether the reader may read SQL on every current node.
pub(crate) async fn read_person_plan_with_sql(
    store: &ControlStore,
    (context, principal_id): (&AuditContext, Uuid),
    (location_id, target, request_id): (Uuid, &str, Uuid),
) -> Result<Option<(LocationWorkRecord, bool)>, ControlError> {
    loop {
        let (transaction, context) = authorize_listing::<crate::authorization::models::Action>(
            begin(store, TransactionMode::Read).await?,
            (context, principal_id),
            (location_id, target),
            DefaultRole::None,
        )
        .await?;
        let (transaction, record, stalled) =
            read_target_work(transaction, (location_id, target, request_id)).await?;
        let Some(mut record) = record.filter(|record| {
            record.requested_by == context.actor
                && matches!(record.request_json.work, LocationWork::Plan { .. })
        }) else {
            commit(transaction).await?;
            return Ok(None);
        };
        if stalled {
            commit(transaction).await?;
            fence_stall(store, (location_id, target, request_id)).await?;
            continue;
        }
        let (transaction, sql) = holds_on_current_nodes(
            transaction,
            principal_id,
            (Action::ViewSql, location_id, target),
        )
        .await?;
        let now = transaction.now;
        let (transaction, due) = query(
            transaction,
            &format!("SELECT request_id FROM sqb_location_work WHERE {UNRECORDED_READ}"),
            unrecorded_read(request_id, now),
        )
        .await?;
        commit(transaction).await?;
        if !due.is_empty() {
            drop(record_plan_read(store, request_id).await);
        }
        if !sql {
            without_code_diffs(&mut record);
        }
        return Ok(Some((record, sql)));
    }
}

fn unrecorded_read(request_id: Uuid, now: chrono::DateTime<chrono::Utc>) -> Vec<Parameter> {
    vec![
        Parameter::Id(request_id),
        Parameter::Time(now - TimeDelta::seconds(PLAN_READ_RECORD_SECONDS)),
    ]
}

/// Record that the requester read their unfinished plan, so the plan reader takes the writer's turn only when a record is due and never fails a read on it.
async fn record_plan_read(store: &ControlStore, request_id: Uuid) -> Result<(), ControlError> {
    let transaction = begin(store, TransactionMode::Write).await?;
    let now = transaction.now;
    let (transaction, _) = query(
        transaction,
        &format!(
            "UPDATE sqb_location_work SET last_polled_at=$3, left_at=NULL WHERE {UNRECORDED_READ}"
        ),
        [unrecorded_read(request_id, now), vec![Parameter::Time(now)]].concat(),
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
        (
            "python_nodes",
            &["identity_diff", "identity_diff_stats"][..],
        ),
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
