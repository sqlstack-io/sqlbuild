//! Error text can quote warehouse data, so each node's needs view.evidence on that node; each read is audited like evidence.

use std::collections::BTreeSet;

use serde_json::json;
use uuid::Uuid;

use crate::authorization::models::Action;
use crate::authorization::types::PermissionScope;
use crate::runs::models::{RunNodeErrorKey, RunNodeErrorRead};
use crate::warehouse_history::_helpers::run_failures::{
    audit_node_error_reads, read_node_failures,
};
use crate::warehouse_history::constants::MAX_NODE_ERRORS_PER_READ;
use dagnet_auth::access::main::decisions::decide_person_grants::decide_person_grants;
use dagnet_auth::access::main::decisions::deny_authorization::deny;
use dagnet_auth::credentials::constants::ANONYMOUS_PRINCIPAL;
use dagnet_auth::credentials::models::AuditContext;
use dagnet_server::api::models::DefaultRole;
use dagnet_store::store::errors::ControlError;
use dagnet_store::store::main::begin::begin;
use dagnet_store::store::main::commit::commit;
use dagnet_store::store::models::{ControlStore, TransactionMode};

/// Each listed node's error in its run of this target, in the order asked, a refused node refused on its own entry.
pub async fn read_person_run_node_errors(
    store: &ControlStore,
    ((context, principal_id), default_role): ((&AuditContext, Uuid), DefaultRole),
    (location_id, target): (Uuid, &str),
    keys: &[RunNodeErrorKey],
) -> Result<Vec<RunNodeErrorRead>, ControlError> {
    if keys.is_empty() || keys.len() > MAX_NODE_ERRORS_PER_READ {
        return Err(ControlError::Invalid(format!(
            "ask for 1 to {MAX_NODE_ERRORS_PER_READ} node errors at a time, not {}",
            keys.len()
        )));
    }
    let scope_of = |nodes: BTreeSet<String>| PermissionScope {
        action: Action::ViewEvidence,
        location_id: Some(location_id),
        target: Some(target.into()),
        nodes,
    };
    let scopes: Vec<PermissionScope> = keys
        .iter()
        .map(|key| scope_of([key.node_key.clone()].into()))
        .collect();
    let context = AuditContext {
        actor: if principal_id == ANONYMOUS_PRINCIPAL {
            context.actor.clone()
        } else {
            format!("principal:{principal_id}")
        },
        granting_role: "none".into(),
        ..context.clone()
    };
    let transaction = begin(store, TransactionMode::Read).await?;
    let (transaction, grants) =
        decide_person_grants(transaction, (principal_id, default_role), (target, &scopes)).await?;
    let Some(grants) = grants else {
        let asked = scope_of(keys.iter().map(|key| key.node_key.clone()).collect());
        return deny(
            transaction,
            &context,
            json!(asked),
            "authenticated active person required",
        )
        .await;
    };
    let (transaction, found) =
        read_node_failures(transaction, (location_id, target), (keys, &grants)).await?;
    let (transaction, reads) =
        audit_node_error_reads(transaction, context, (keys, &scopes), (grants, &found)).await?;
    commit(transaction).await?;
    Ok(reads)
}
