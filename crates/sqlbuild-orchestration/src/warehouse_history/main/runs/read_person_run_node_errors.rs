//! Error text can quote warehouse data, so each node's needs view.evidence on that node; each read is audited like evidence.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use uuid::Uuid;

use crate::authorization::_helpers::custom_roles::denial_reason;
use crate::authorization::_helpers::person_grants::{
    GrantDecision, decide_grant, person_role_rows,
};
use crate::authorization::main::decisions::deny_authorization::deny;
use crate::credentials::main::audit::append_audit::append_audit;
use crate::credentials::models::{Action, AuditContext, DefaultRole, PermissionScope};
use crate::runs::models::{RunChangeRequest, RunNodeErrorKey, RunNodeErrorRead, RunNodeFailure};
use crate::snapshots::main::reads::read_snapshot_nodes::read_snapshot_nodes;
use crate::store::errors::ControlError;
use crate::store::main::{begin::begin, commit::commit, query::query};
use crate::store::models::{ControlStore, Parameter, TransactionMode};

/// The most nodes one read asks for.
pub const MAX_NODE_ERRORS_PER_READ: usize = 100;

/// Each listed node's error in its run of this location and target, in the order asked. A node the person may not
/// read is refused on its own entry, and audited as a denial; one not in that run has neither error nor refusal.
pub async fn read_person_run_node_errors(
    store: &ControlStore,
    (context, principal_id): (&AuditContext, Uuid),
    (location_id, target): (Uuid, &str),
    keys: &[RunNodeErrorKey],
) -> Result<Vec<RunNodeErrorRead>, ControlError> {
    if keys.is_empty() || keys.len() > MAX_NODE_ERRORS_PER_READ {
        return Err(ControlError::Invalid(format!(
            "ask for 1 to {MAX_NODE_ERRORS_PER_READ} node errors at a time, not {}",
            keys.len()
        )));
    }
    let scope_of = |node_key: &str| PermissionScope {
        action: Action::ViewEvidence,
        location_id: Some(location_id),
        target: Some(target.into()),
        nodes: [node_key.into()].into(),
    };
    let mut context = AuditContext {
        actor: format!("principal:{principal_id}"),
        granting_role: "none".into(),
        ..context.clone()
    };
    let (transaction, rows) = person_role_rows(
        begin(store, TransactionMode::Read).await?,
        principal_id,
        Some(target.into()),
    )
    .await?;
    let Some(rows) = rows else {
        let scope = PermissionScope {
            nodes: keys.iter().map(|key| key.node_key.clone()).collect(),
            ..scope_of("")
        };
        return deny(
            transaction,
            &context,
            json!(scope),
            "authenticated active person required",
        )
        .await;
    };
    let decisions = keys
        .iter()
        .map(
            |key| match decide_grant(&rows, &scope_of(&key.node_key), DefaultRole::None) {
                GrantDecision::Granted(role) => Ok(Ok(role)),
                GrantDecision::Denied(missing) => {
                    denial_reason(Action::ViewEvidence, &missing).map(Err)
                }
            },
        )
        .collect::<Result<Vec<_>, _>>()?;
    let granted: Vec<&RunNodeErrorKey> = keys
        .iter()
        .zip(&decisions)
        .filter(|(_, decision)| decision.is_ok())
        .map(|(key, _)| key)
        .collect();
    let (mut transaction, found) = if granted.is_empty() {
        (transaction, BTreeMap::new())
    } else {
        read_failures(transaction, (location_id, target), &granted).await?
    };
    let mut reads = Vec::with_capacity(keys.len());
    for (key, decision) in keys.iter().zip(decisions) {
        let scope = json!(scope_of(&key.node_key));
        let mut read = RunNodeErrorRead {
            run_id: key.run_id,
            node_key: key.node_key.clone(),
            error: None,
            refusal: None,
            decision_id: None,
        };
        match decision {
            Ok(role) => {
                read.error = found.get(&(key.run_id, key.node_key.clone())).cloned();
                context.granting_role = role;
                transaction = append_audit(
                    transaction,
                    &context,
                    (Uuid::now_v7(), "error.read"),
                    (
                        scope,
                        json!(null),
                        json!({"run_id": key.run_id, "found": read.error.is_some()}),
                    ),
                )
                .await?;
            }
            Err((audited, shown)) => {
                let decision_id = Uuid::now_v7();
                context.granting_role = "none".into();
                transaction = append_audit(
                    transaction,
                    &context,
                    (decision_id, "authorization.denied"),
                    (
                        scope,
                        json!(null),
                        json!({"decision_id": decision_id, "allowed": false, "reason": audited}),
                    ),
                )
                .await?;
                read.refusal = Some(shown);
                read.decision_id = Some(decision_id);
            }
        }
        reads.push(read);
    }
    commit(transaction).await?;
    Ok(reads)
}

type Failures = BTreeMap<(Uuid, String), RunNodeFailure>;

/// The listed nodes' failures in one statement, and their project paths from each run's snapshot.
async fn read_failures(
    transaction: crate::store::models::ControlTransaction,
    (location_id, target): (Uuid, &str),
    keys: &[&RunNodeErrorKey],
) -> Result<(crate::store::models::ControlTransaction, Failures), ControlError> {
    let mut parameters = vec![Parameter::Id(location_id), Parameter::Text(target.into())];
    let mut pairs = Vec::with_capacity(keys.len());
    for key in keys {
        let at = parameters.len();
        pairs.push(format!("(${},${})", at + 1, at + 2));
        parameters.push(Parameter::Id(key.run_id));
        parameters.push(Parameter::Text(key.node_key.clone()));
    }
    let (mut transaction, rows) = query(
        transaction,
        &format!(
            "SELECT r.run_id, r.snapshot_id, n.node_key, n.error_code, e.payload FROM sqb_runs r \
             JOIN sqb_run_nodes n ON n.run_id=r.run_id AND n.kind='node' \
             LEFT JOIN recall_events e ON e.storage_id=n.finished_storage_id \
             WHERE r.location_id=$1 AND r.target=$2 AND (r.run_id, n.node_key) IN ({})",
            pairs.join(",")
        ),
        parameters,
    )
    .await?;
    let decode = |value: &Value| {
        serde_json::from_value::<Uuid>(value.clone())
            .map_err(|error| ControlError::Invalid(error.to_string()))
    };
    let mut by_snapshot: BTreeMap<Uuid, BTreeSet<String>> = BTreeMap::new();
    let mut found = Vec::with_capacity(rows.len());
    for row in rows {
        let node_key = row["node_key"].as_str().unwrap_or_default().to_owned();
        let (message, phase) = match &row["payload"] {
            Value::Null => (None, None),
            payload => serde_json::from_value::<RunChangeRequest>(payload["change"].clone())
                .map_err(|error| ControlError::Invalid(error.to_string()))?
                .change
                .node_failure(),
        };
        let snapshot_id = decode(&row["snapshot_id"])?;
        by_snapshot
            .entry(snapshot_id)
            .or_default()
            .insert(node_key.clone());
        found.push((
            decode(&row["run_id"])?,
            snapshot_id,
            RunNodeFailure {
                node_key,
                error_code: row["error_code"].as_str().map(str::to_owned),
                message,
                path: None,
                phase,
                url: None,
                logs_url: None,
            },
        ));
    }
    let mut paths: BTreeMap<(Uuid, String), String> = BTreeMap::new();
    for (snapshot_id, selection) in by_snapshot {
        let nodes;
        (transaction, nodes) = read_snapshot_nodes(transaction, snapshot_id, &selection).await?;
        for (node_key, node) in nodes {
            if let Some(path) = node.definition.get("path").and_then(Value::as_str) {
                paths.insert((snapshot_id, node_key), path.replace('\\', "/"));
            }
        }
    }
    let failures = found
        .into_iter()
        .map(|(run_id, snapshot_id, mut failure)| {
            failure.path = paths.get(&(snapshot_id, failure.node_key.clone())).cloned();
            ((run_id, failure.node_key.clone()), failure)
        })
        .collect();
    Ok((transaction, failures))
}
