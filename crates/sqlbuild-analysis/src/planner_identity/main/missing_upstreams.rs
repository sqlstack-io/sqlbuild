//! Upstream dependencies of selected keys that neither scope nor warehouse provides.

use std::collections::{HashMap, HashSet};

use dagnet_selector_syntax::selector::constants::SINK_RESOURCE;

use crate::planner_identity::constants::{
    DBT_REF_RESOURCE, LOAD_RESOURCE, MODEL_RESOURCE, SEED_RESOURCE, SOURCE_RESOURCE,
    SQL_TEST_RESOURCE, TABLE_FN_RESOURCE, UDF_RESOURCE,
};
use crate::planner_identity::models::{AvailableUpstreams, MissingUpstream};
use dagnet_planner::planner_identity::models::GraphKey;

/// Missing upstreams, most dependents first, skipping loads, whose dependencies only order them, and functions, which aren't relations, so a model calling a missing one fails when it runs; a deferring plan checks unselected models and seeds in the deferred target, except a sink's model, which it always reads on its own target.
pub fn missing_upstreams(
    selected_keys: &[GraphKey],
    upstream_deps: &HashMap<GraphKey, Vec<GraphKey>>,
    available: &AvailableUpstreams,
) -> Vec<MissingUpstream> {
    let selected: HashSet<&GraphKey> = selected_keys.iter().collect();
    let mut missing: HashMap<GraphKey, Vec<GraphKey>> = HashMap::new();
    for selected_key in selected_keys {
        if selected_key.kind == LOAD_RESOURCE {
            continue;
        }
        for dep_key in upstream_deps.get(selected_key).into_iter().flatten() {
            if [
                SQL_TEST_RESOURCE,
                DBT_REF_RESOURCE,
                SOURCE_RESOURCE,
                LOAD_RESOURCE,
                UDF_RESOURCE,
                TABLE_FN_RESOURCE,
            ]
            .contains(&dep_key.kind.as_str())
                || selected.contains(dep_key)
                || available.satisfied_keys.contains(dep_key)
                || match &available.deferred_relations {
                    Some(deferred)
                        if selected_key.kind != SINK_RESOURCE
                            && [MODEL_RESOURCE, SEED_RESOURCE].contains(&dep_key.kind.as_str()) =>
                    {
                        deferred.contains(&dep_key.name)
                    }
                    _ => available.existing_relations.contains(&dep_key.name),
                }
            {
                continue;
            }
            missing
                .entry(dep_key.clone())
                .or_default()
                .push(selected_key.clone());
        }
    }
    let mut entries: Vec<MissingUpstream> = missing
        .into_iter()
        .map(|(key, mut required_by)| {
            required_by.sort();
            MissingUpstream { key, required_by }
        })
        .collect();
    entries.sort_by(|left, right| {
        right
            .required_by
            .len()
            .cmp(&left.required_by.len())
            .then_with(|| left.key.cmp(&right.key))
    });
    entries
}
