use crate::declarations::constants::{SEED_KEY_PREFIX, SHARED_READ_HINT};
use dagnet_server::groups::models::GroupWaits;
use dagnet_store::store::errors::ControlError;
use std::collections::{BTreeMap, BTreeSet};
/// The members of `group` each member of `selections` waits for through `deps`, less those `exclusions` names, which it reads without waiting for.
pub fn group_waits(
    selections: &BTreeMap<String, BTreeSet<String>>,
    deps: &BTreeMap<String, BTreeSet<String>>,
    (group, exclusions): (&str, &BTreeMap<String, BTreeSet<String>>),
) -> Result<GroupWaits, ControlError> {
    dagnet_server::groups::main::group_waits::group_waits(
        selections,
        deps,
        (group, exclusions),
        (|key| key.starts_with(SEED_KEY_PREFIX), SHARED_READ_HINT),
    )
}
