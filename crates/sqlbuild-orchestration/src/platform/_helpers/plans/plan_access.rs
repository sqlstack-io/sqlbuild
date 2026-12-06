//! A plan read only by the person who asked for it, and whether they may read SQL on every current node.

use uuid::Uuid;

use crate::authorization::main::decisions::authorize_listing::authorize_listing;
use crate::credentials::models::{Action, AuditContext, DefaultRole};
use crate::platform::_helpers::plans::plan_members::plans_mut;
use crate::platform::main::work::_read_target_work::read_target_work;
use crate::platform::models::{LocationWork, LocationWorkOutcome, LocationWorkRecord};
use crate::snapshots::main::write_sets::holds_on_current_nodes::holds_on_current_nodes;
use crate::store::errors::ControlError;
use crate::store::main::{begin::begin, commit::commit};
use crate::store::models::{ControlStore, TransactionMode};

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
    if !sql {
        without_code_diffs(&mut record);
    }
    Ok(Some((record, sql)))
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
