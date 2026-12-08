//! Whether a listed relation is one SQLBuild created for its own work.

use std::collections::HashSet;

use crate::janitor_planning::main::parse_archive_name::parse_archive_name;
use crate::janitor_planning::main::query_diff_artifact_parts::query_diff_artifact_parts;
use crate::work_relations::_helpers::bases::work_relation_bases;

/// A work relation named after a relation in `listed` (lower-cased), or a parsing archive or query-diff artifact.
#[must_use]
pub fn is_work_relation_name(name: &str, listed: &HashSet<String>) -> bool {
    parse_archive_name(name).is_some()
        || query_diff_artifact_parts(name).is_some()
        || work_relation_bases(&name.to_lowercase())
            .into_iter()
            .any(|base| listed.contains(base))
}
