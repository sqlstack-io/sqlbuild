//! The nodes earlier members of a planned group build, held for the plan of one member.

use std::cell::RefCell;
use std::collections::BTreeSet;

use sqlbuild_core::thread_scope::main::with_thread_value::with_thread_value;

thread_local! {
    /// Per thread, since a location plans one member at a time on the thread that runs its plan.
    static GROUP_UPSTREAM: RefCell<BTreeSet<String>> = const { RefCell::new(BTreeSet::new()) };
}

/// Run `run` counting `upstream` as built, restoring what was counted before.
pub(crate) fn with_upstream<T>(upstream: BTreeSet<String>, run: impl FnOnce() -> T) -> T {
    with_thread_value(&GROUP_UPSTREAM, upstream, run)
}

/// The `kind:name` keys the running plan counts as built by earlier group members; empty outside a member's plan.
pub(crate) fn upstream() -> BTreeSet<String> {
    GROUP_UPSTREAM.with(|current| current.borrow().clone())
}
