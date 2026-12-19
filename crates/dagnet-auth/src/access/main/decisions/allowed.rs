//! The actions a person's role rows allow on a node set.

use std::collections::BTreeSet;

use uuid::Uuid;

use crate::access::main::decisions::decide_grant::decide_grant;
use crate::access::models::{GrantDecision, PermissionScope};
use crate::access::types::{AccessAction, AmbientGrant};
use dagnet_store::store::types::Row;

/// Actions granted on every node, or on at least one node of a non-empty set.
pub fn allowed<A: AccessAction>(
    rows: &[Row],
    (location_id, target): (Option<Uuid>, Option<String>),
    nodes: &BTreeSet<String>,
    default_role: impl AmbientGrant<A> + Copy,
) -> Vec<A> {
    A::actions()
        .iter()
        .copied()
        .filter(|action| {
            let scope = PermissionScope {
                action: *action,
                location_id,
                target: target.clone(),
                nodes: nodes.clone(),
            };
            match decide_grant(rows, &scope, default_role) {
                GrantDecision::Granted(_) => true,
                GrantDecision::Denied(missing) => missing.len() < nodes.len(),
            }
        })
        .collect()
}
