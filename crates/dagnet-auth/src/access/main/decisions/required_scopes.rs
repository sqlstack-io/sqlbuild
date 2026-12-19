//! The permissions adding a password person needs, read cheaply before hashing and then decided under lock.

use crate::access::models::{BuiltinRole, PermissionScope};
use crate::access::types::AccessAction;

/// `user.manage` everywhere, and `role.assign` everywhere when a role is given.
pub fn required_scopes<A: AccessAction>(role: Option<BuiltinRole>) -> Vec<PermissionScope<A>> {
    let assign = role.map(|_| PermissionScope::action(A::ROLE_ASSIGN, None));
    std::iter::once(PermissionScope::action(A::USER_MANAGE, None))
        .chain(assign)
        .collect()
}
