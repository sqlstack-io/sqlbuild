//! Build group selections and node lineage for the wait graph tests.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;
use uuid::Uuid;

use crate::declarations::main::groups::group_dependencies::group_dependencies;
use crate::declarations::main::groups::group_wait_reasons::group_wait_reasons;
use crate::declarations::models::JobDefinition;
use crate::declarations::tests::test_types::Pairs;
use crate::snapshots::models::{SnapshotInput, SnapshotNode};
use crate::store::errors::ControlError;

pub(crate) fn map(pairs: Pairs) -> BTreeMap<String, BTreeSet<String>> {
    pairs
        .iter()
        .map(|(key, values)| {
            (
                (*key).to_owned(),
                values.iter().map(|value| (*value).to_owned()).collect(),
            )
        })
        .collect()
}

/// `members` jobs over one acyclic chain of nodes, each node reading the one before it, where the first job also builds a tail reading the last node.
pub(crate) fn chained_group(
    members: usize,
    nodes_per_member: usize,
) -> (
    BTreeMap<String, BTreeSet<String>>,
    BTreeMap<String, BTreeSet<String>>,
) {
    let node = |index: usize| format!("model:m{index}");
    let last: usize = members * nodes_per_member - 1;
    let mut selections: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for member in 0..members {
        let first: usize = member * nodes_per_member;
        selections.insert(
            format!("job_{member:03}"),
            (first..first + nodes_per_member).map(node).collect(),
        );
    }
    selections
        .entry("job_000".to_owned())
        .or_default()
        .insert("model:tail".to_owned());
    let mut deps: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for index in 1..=last {
        deps.insert(node(index), BTreeSet::from([node(index - 1)]));
    }
    deps.insert("model:tail".to_owned(), BTreeSet::from([node(last)]));
    (selections, deps)
}

/// Group `nightly` of `members` jobs in a chain, each selecting `nodes_per_member` nodes that read all of `nodes_between` unselected nodes, which read every node of the member before.
pub(crate) fn dense_member_chain(
    members: usize,
    (nodes_per_member, nodes_between): (usize, usize),
) -> SnapshotInput {
    let own = |member: usize| -> Vec<String> {
        (0..nodes_per_member)
            .map(|index| format!("model:member_{member}_{index}"))
            .collect()
    };
    let mut lineage: Vec<(String, Vec<String>)> =
        own(0).into_iter().map(|key| (key, Vec::new())).collect();
    let mut selections: Vec<(String, Vec<String>)> = vec![("job_00".to_owned(), own(0))];
    for member in 1..members {
        let between: Vec<String> = (0..nodes_between)
            .map(|index| format!("model:between_{member}_{index}"))
            .collect();
        lineage.extend(between.iter().map(|key| (key.clone(), own(member - 1))));
        lineage.extend(own(member).into_iter().map(|key| (key, between.clone())));
        selections.push((format!("job_{member:02}"), own(member)));
    }
    fn borrowed(pairs: &[(String, Vec<String>)]) -> Vec<(&str, Vec<&str>)> {
        pairs
            .iter()
            .map(|(key, values)| (key.as_str(), values.iter().map(String::as_str).collect()))
            .collect()
    }
    group_snapshot(&borrowed(&lineage), &borrowed(&selections), &[])
}

/// A snapshot whose models read the nodes `lineage` lists.
pub(crate) fn input(lineage: &[(&str, Vec<&str>)]) -> SnapshotInput {
    SnapshotInput {
        location_id: Uuid::nil(),
        target: "development".into(),
        generation: 1,
        git_revision: None,
        git_dirty: false,
        git_author: None,
        image_id: None,
        environment_hash: "orders-environment".into(),
        sqb_version: crate::releases::constants::TEST_RELEASE.into(),
        nodes: lineage
            .iter()
            .map(|(key, deps)| {
                (
                    (*key).to_owned(),
                    SnapshotNode {
                        kind: "model".into(),
                        definition: json!({"deps": deps}),
                        raw_sql: None,
                        compiled_sql: None,
                        python_source: None,
                    },
                )
            })
            .collect(),
        documents: BTreeMap::new(),
    }
}

/// Member jobs selecting the nodes `selections` lists.
pub(crate) fn jobs(selections: &[(&str, Vec<&str>)]) -> BTreeMap<String, JobDefinition> {
    selections
        .iter()
        .map(|(name, selection)| {
            let definition =
                json!({"description": format!("Build {name}"), "selection": selection});
            (
                (*name).to_owned(),
                serde_json::from_value(definition).expect("job definition"),
            )
        })
        .collect()
}

/// The group waits of members `selections` over `lineage`.
pub(crate) fn waits(
    lineage: &[(&str, Vec<&str>)],
    selections: &[(&str, Vec<&str>)],
) -> Result<BTreeMap<String, BTreeSet<String>>, ControlError> {
    let jobs = jobs(selections);
    let members: BTreeSet<String> = jobs.keys().cloned().collect();
    group_dependencies(
        ("orders_job_group", &input(lineage)),
        &jobs,
        (&members, &BTreeMap::new()),
    )
    .map(|waits| waits.waits)
}

/// A snapshot publishing `selections` as the members of job group `nightly` over `lineage`, with the waits publication derives; `exclusions` names each member's `wait_for = { exclude }`.
pub(crate) fn group_snapshot(
    lineage: &[(&str, Vec<&str>)],
    selections: &[(&str, Vec<&str>)],
    exclusions: &[(&str, Vec<&str>)],
) -> SnapshotInput {
    let mut snapshot = input(lineage);
    let jobs = jobs(selections);
    let members: BTreeSet<String> = jobs.keys().cloned().collect();
    let exclusions: BTreeMap<String, BTreeSet<String>> = exclusions
        .iter()
        .map(|(member, excluded)| {
            let excluded = excluded.iter().map(|job| (*job).to_owned()).collect();
            ((*member).to_owned(), excluded)
        })
        .collect();
    let waits = group_dependencies(("nightly", &snapshot), &jobs, (&members, &exclusions))
        .expect("group waits");
    let group = json!({
        "description": "Nightly",
        "selection": [],
        "jobs": waits.waits,
        "wait_reasons": group_wait_reasons(&snapshot, &jobs, &waits.lineage),
        "not_waited_for": waits.not_waited_for,
    });
    snapshot
        .documents
        .insert("groups".into(), json!({ "nightly": group }));
    snapshot.documents.insert("jobs".into(), json!(jobs));
    snapshot
}
