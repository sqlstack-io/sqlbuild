//! Whether a relation is one SQLBuild created for its own work.

use crate::janitor_planning::constants::QUERY_DIFF_ARTIFACT_PREFIX;
use crate::janitor_planning::main::is_archive_lookalike_name::is_archive_lookalike_name;
use crate::work_relations::constants::{
    BATCH_IDENTITY_HEX_DIGITS, DELTA_RELATION_SUFFIX, WORK_RELATION_INFIXES,
    WORK_RELATION_SUFFIXES,
};

/// Build staging, deltas and swap tables, janitor archives and query-diff artifacts, ignoring case.
#[must_use]
pub fn is_work_relation_name(name: &str) -> bool {
    let folded: String = name.to_lowercase();
    WORK_RELATION_SUFFIXES
        .iter()
        .any(|suffix| folded.ends_with(suffix))
        || WORK_RELATION_INFIXES
            .iter()
            .any(|infix| folded.contains(infix))
        || is_batch_delta_name(&folded)
        || is_archive_lookalike_name(name)
        || folded.starts_with(QUERY_DIFF_ARTIFACT_PREFIX)
}

/// A concurrent microbatch's delta: `__delta_` and its batch identity end the name.
fn is_batch_delta_name(folded: &str) -> bool {
    let Some(split) = folded.len().checked_sub(BATCH_IDENTITY_HEX_DIGITS) else {
        return false;
    };
    match (folded.get(..split), folded.get(split..)) {
        (Some(head), Some(identity)) => {
            head.strip_suffix('_')
                .is_some_and(|head| head.ends_with(DELTA_RELATION_SUFFIX))
                && identity.bytes().all(|byte| byte.is_ascii_hexdigit())
        }
        _ => false,
    }
}
