//! The check keys of the audit failures a run let through, so `failed:` leaves them out as Recall does.

use std::collections::BTreeSet;

use sqlbuild_core::nested_progress::main::audit_resource_id::audit_resource_id;
use uuid::Uuid;

use crate::runs::constants::AUDIT_KEY_PREFIX;
use crate::warehouse_history::_helpers::run_recall::ignored_audits_in;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::models::ControlTransaction;

/// The run node keys under which `run_id` and its current group members recorded the error-severity audit failures they ignored: an attached audit's `audit:<name>:<kind>:<target>[:<column>]`, and `audit:<name>`, under which a singular audit reports.
pub(crate) async fn read_ignored_audit_checks(
    transaction: ControlTransaction,
    run_id: Uuid,
) -> Result<(ControlTransaction, BTreeSet<String>), ControlError> {
    let (transaction, ignored) = ignored_audits_in(transaction, run_id).await?;
    let mut keys: BTreeSet<String> = BTreeSet::new();
    for audit in ignored {
        if let Some(kind) = &audit.attached_target_kind {
            keys.insert(audit_resource_id(
                &audit.audit_name,
                kind,
                (
                    audit.attached_target_name.as_deref(),
                    audit.attached_column_name.as_deref(),
                ),
            ));
        }
        keys.insert(format!("{AUDIT_KEY_PREFIX}{}", audit.audit_name));
    }
    Ok((transaction, keys))
}
