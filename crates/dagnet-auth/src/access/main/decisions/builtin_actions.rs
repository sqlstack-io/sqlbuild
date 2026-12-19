//! A built-in role's actions, in the host's vocabulary order.

use crate::access::models::BuiltinRole;
use crate::access::types::AccessAction;

/// A built-in role's actions on every node, in vocabulary order.
pub fn builtin_actions<A: AccessAction>(role: BuiltinRole) -> Vec<A> {
    A::actions()
        .iter()
        .copied()
        .filter(|action| A::builtin_allows(role, *action))
        .collect()
}
