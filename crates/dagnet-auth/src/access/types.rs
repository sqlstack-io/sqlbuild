//! The host hooks the grant decision reads: its action vocabulary, its administration actions, what built-in roles allow of it, and what a request holds without a grant.

use serde::{Deserialize, Serialize};

use crate::access::models::BuiltinRole;

/// The host's closed action vocabulary and what each built-in role allows of it; the grant decision knows actions only through this.
pub trait AccessAction: Copy + Ord + Serialize + for<'de> Deserialize<'de> + 'static {
    /// Every action, in vocabulary order.
    fn actions() -> &'static [Self];
    /// Whether a built-in role allows `action` on every node.
    fn builtin_allows(role: BuiltinRole, action: Self) -> bool;
    /// The action that lets a person see a location and its granting roles.
    const VIEW: Self;
    /// The action that adds, changes and lists people and service accounts.
    const USER_MANAGE: Self;
    /// The action that assigns roles to principals.
    const ROLE_ASSIGN: Self;
}

/// What a request holds without any grant: the granting role it names for `action`, or nothing.
pub trait AmbientGrant<A> {
    fn ambient_grant(&self, action: A) -> Option<String>;
}
