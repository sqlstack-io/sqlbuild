//! Why a declaration's `targets` names a target the project does not configure.

use std::collections::BTreeSet;

/// The problem with `declared` when it names a target outside `known`, naming the first such name and every real one; `None` when each name is real.
pub fn unknown_target(declared: &[String], known: &BTreeSet<String>) -> Option<String> {
    let unknown: &String = declared.iter().find(|name| !known.contains(*name))?;
    let known: Vec<&str> = known.iter().map(String::as_str).collect();
    Some(format!(
        "targets names unknown target '{unknown}'; the project's targets are {}",
        known.join(", ")
    ))
}
