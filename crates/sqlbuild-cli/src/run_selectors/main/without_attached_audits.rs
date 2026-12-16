//! A past run's node keys without the attached audits a node among them already brings.

use std::collections::BTreeSet;

use sqlbuild_selector_syntax::selector::constants::AUDIT_KIND;

/// `nodes` less each attached audit whose node is among them: selecting the node selects its audits, while the audit's name alone would select every audit of that name.
pub fn without_attached_audits(nodes: &BTreeSet<String>) -> impl Iterator<Item = &String> {
    nodes
        .iter()
        .filter(|node| attached_node(node).is_none_or(|attached| !nodes.contains(&attached)))
}

/// The `<kind>:<name>` an attached audit's key `audit:<name>:<kind>:<name>[:<column>]` checks, or None for any other key.
fn attached_node(node: &str) -> Option<String> {
    let mut parts = node
        .strip_prefix(AUDIT_KIND)?
        .strip_prefix(':')?
        .splitn(4, ':');
    let (_name, kind, name) = (parts.next()?, parts.next()?, parts.next()?);
    Some(format!("{kind}:{name}"))
}
