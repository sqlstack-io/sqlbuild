//! One planned model's diff text, under the plan's authorization, and only with view.sql.

use uuid::Uuid;

use crate::platform::_helpers::plans::plan_access::read_person_plan_with_sql;
use crate::platform::_helpers::plans::plan_diffs::read_plan_diff;
use crate::platform::_helpers::plans::plan_members::{member_diff_key, member_plan};
use crate::platform::models::{LocationWorkOutcome, PlanDiffRead};
use dagnet_auth::credentials::models::AuditContext;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};

/// The model's diff the plan stored beside its document; `None` without one or without view.sql everywhere.
pub async fn read_person_plan_diff(
    store: &ControlStore,
    reader: (&AuditContext, Uuid),
    (plan, (member, model)): ((Uuid, &str, Uuid), (Option<&str>, &str)),
) -> Result<Option<PlanDiffRead>, ControlError> {
    let Some((record, true)) = read_person_plan_with_sql(store, reader, plan).await? else {
        return Ok(None);
    };
    let Some(LocationWorkOutcome::Plan { document, .. }) =
        record.result_json.map(|result| result.outcome)
    else {
        return Ok(None);
    };
    if member_plan(document, member)?.is_none() {
        return Ok(None);
    }
    let key = member_diff_key(member, model);
    let (transaction, diff) =
        read_plan_diff(begin(store, TransactionMode::Read).await?, (plan.2, &key)).await?;
    commit(transaction).await?;
    Ok(diff.map(|diff| PlanDiffRead {
        model: model.to_owned(),
        diff,
    }))
}
