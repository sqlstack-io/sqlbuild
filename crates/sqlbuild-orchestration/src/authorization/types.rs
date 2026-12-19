//! The host hooks the grant decision reads: its action vocabulary, what built-in roles allow of it, and what a request holds without a grant.

use serde::{Deserialize, Serialize};

use crate::authorization::models::BuiltinRole;

/// The host's closed action vocabulary and what each built-in role allows of it; the grant decision knows actions only through this.
pub(crate) trait AccessAction:
    Copy + Ord + Serialize + for<'de> Deserialize<'de> + 'static
{
    /// Every action, in vocabulary order.
    fn actions() -> &'static [Self];
    /// Whether a built-in role allows `action` on every node.
    fn builtin_allows(role: BuiltinRole, action: Self) -> bool;
}

/// What a request holds without any grant: the granting role it names for `action`, or nothing.
pub(crate) trait AmbientGrant<A> {
    fn ambient_grant(&self, action: A) -> Option<String>;
}
