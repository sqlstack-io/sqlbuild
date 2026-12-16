//! Explicit upstream source selector eligibility.

use crate::assembly::project::types::ObjectKey;
use crate::planner_scope::constants::{NAME, SOURCE};
use sqlbuild_selector_syntax::selector::errors::SelectorError;
use sqlbuild_selector_syntax::selector::main::parse_selector::parse_selector;
use sqlbuild_selector_syntax::selector::models::ParsedSelector;
use std::collections::HashSet;

/// Selected sources named by a `name` or `source` selector, only `+`-prefixed ones if `upstream_only`.
pub fn source_selectors(
    select: &[String],
    names: &[(String, ObjectKey)],
    selected: &[ObjectKey],
    upstream_only: bool,
) -> Result<HashSet<ObjectKey>, SelectorError> {
    let mut keys: HashSet<ObjectKey> = HashSet::new();
    for part in select
        .iter()
        .flat_map(|raw| raw.split_whitespace())
        .flat_map(|token| token.split(','))
    {
        let ParsedSelector::Kind {
            kind,
            value,
            upstream,
            ..
        } = parse_selector(part)?
        else {
            continue;
        };
        if upstream_only && !upstream {
            continue;
        }
        if kind != NAME && kind != SOURCE {
            continue;
        }
        if let Some((_, key)) = names.iter().rev().find(|(name, _)| name == &value)
            && key.0 == SOURCE
            && selected.contains(key)
        {
            keys.insert(key.clone());
        }
    }
    Ok(keys)
}
