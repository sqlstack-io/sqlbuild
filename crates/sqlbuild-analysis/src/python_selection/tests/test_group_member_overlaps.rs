//! A job group whose members build the same node is refused, naming every such node and the terms that select it.

use std::collections::BTreeMap;

use crate::graph::main::build_project_graph::build_project_graph;
use crate::graph::models::{GraphResource, ProjectGraph};
use crate::python_selection::_helpers::group_members::OVERLAP_WORK;
use crate::python_selection::constants::OVERLAP_HINT;
use crate::python_selection::main::group_member_overlaps::group_member_overlaps;
use crate::python_selection::models::{PythonSelectionGraph, SqlSelectionGraph};
use crate::python_selection::tests::helpers::{
    key, overlap_python_graph, overlap_shop_graph, owned,
};
use crate::python_selection::tests::test_types::{GroupOverlapTestCase, LargeOverlapTestCase};

#[test]
fn given_group_members_when_two_build_one_node_then_every_such_node_is_named_with_its_terms() {
    let test_cases = [
        GroupOverlapTestCase {
            description: "two tags on one model",
            members: &[
                ("finance_job", &["tag:finance"], &[]),
                ("orders_job", &["tag:orders"], &[]),
            ],
            inherited: &[],
            expected_lines: Some(&[
                "node model:revenue is built by 2 members of job group nightly: finance_job selects \
                 it by tag:finance; orders_job selects it by tag:orders",
                OVERLAP_HINT,
            ]),
        },
        GroupOverlapTestCase {
            description: "a tag inherited from a path default names that path default",
            members: &[
                ("finance_job", &["tag:finance"], &[]),
                ("orders_job", &["tag:orders"], &[]),
            ],
            inherited: &[(("model:revenue", "finance"), "[path_defaults.\"marts\"]")],
            expected_lines: Some(&[
                "node model:revenue is built by 2 members of job group nightly: finance_job selects \
                 it by tag:finance (inherited from [path_defaults.\"marts\"]); orders_job selects it \
                 by tag:orders",
                OVERLAP_HINT,
            ]),
        },
        GroupOverlapTestCase {
            description: "a name in one member and a tag in the other",
            members: &[
                ("finance_job", &["revenue"], &[]),
                ("orders_job", &["tag:orders"], &[]),
            ],
            inherited: &[],
            expected_lines: Some(&[
                "node model:revenue is built by 2 members of job group nightly: finance_job selects \
                 it by revenue; orders_job selects it by tag:orders",
                OVERLAP_HINT,
            ]),
        },
        GroupOverlapTestCase {
            description: "one managed source named by two members",
            members: &[
                ("customers_job", &["source:raw_orders", "customers"], &[]),
                ("orders_job", &["source:raw_orders"], &[]),
            ],
            inherited: &[],
            expected_lines: Some(&[
                "node source:raw_orders is built by 2 members of job group nightly: customers_job \
                 selects it by source:raw_orders; orders_job selects it by source:raw_orders",
                OVERLAP_HINT,
            ]),
        },
        GroupOverlapTestCase {
            description: "members that share only an upstream function and read one unmanaged source",
            members: &[
                ("customers_job", &["customers"], &[]),
                ("orders_job", &["orders"], &[]),
            ],
            inherited: &[],
            expected_lines: None,
        },
        GroupOverlapTestCase {
            description: "an exclude in one member removes the overlap",
            members: &[
                ("finance_job", &["tag:finance"], &[]),
                ("orders_job", &["tag:orders"], &["revenue"]),
            ],
            inherited: &[],
            expected_lines: None,
        },
        GroupOverlapTestCase {
            description: "several shared nodes are listed together, sorted",
            members: &[
                ("finance_job", &["tag:finance", "stg_orders"], &[]),
                ("orders_job", &["tag:orders"], &[]),
            ],
            inherited: &[],
            expected_lines: Some(&[
                "node model:revenue is built by 2 members of job group nightly: finance_job selects \
                 it by tag:finance; orders_job selects it by tag:orders",
                "node model:stg_orders is built by 2 members of job group nightly: finance_job \
                 selects it by stg_orders; orders_job selects it by tag:orders",
                OVERLAP_HINT,
            ]),
        },
        GroupOverlapTestCase {
            description: "a seed two members reach only through + is named for both",
            members: &[
                ("customers_job", &["+customers"], &[]),
                (
                    "orders_job",
                    &["+orders"],
                    &["stg_orders", "source:raw_orders"],
                ),
            ],
            inherited: &[],
            expected_lines: Some(&[
                "node seed:regions is built by 2 members of job group nightly: customers_job selects \
                 it by +customers; orders_job selects it by +orders",
                OVERLAP_HINT,
            ]),
        },
    ];
    let graph: ProjectGraph = overlap_shop_graph();
    let python: PythonSelectionGraph = overlap_python_graph();
    let sources: Vec<(String, Option<String>)> = vec![
        ("raw_orders".to_owned(), Some("raw_orders".to_owned())),
        ("raw_customers".to_owned(), None),
    ];
    let sql = SqlSelectionGraph {
        graph: &graph,
        sources: &sources,
        loads: &[],
        allow_warehouse_round_trips: false,
    };
    for test_case in test_cases {
        let members: Vec<(String, Vec<String>, Vec<String>)> = test_case
            .members
            .iter()
            .map(|(job, select, exclude)| ((*job).to_owned(), owned(select), owned(exclude)))
            .collect();
        let inherited: BTreeMap<(String, String), String> = test_case
            .inherited
            .iter()
            .map(|((node, tag), table)| {
                (((*node).to_owned(), (*tag).to_owned()), (*table).to_owned())
            })
            .collect();

        let message = group_member_overlaps((sql, &python), "nightly", &members, &inherited);

        let lines: Option<Vec<&str>> = message.as_deref().map(|text| text.lines().collect());
        assert_eq!(
            lines.as_deref(),
            test_case.expected_lines,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_a_large_group_whose_members_all_share_every_node_when_checked_then_every_node_is_listed_with_one_selection_per_member_and_term()
 {
    let test_cases = [
        LargeOverlapTestCase {
            description: "20 members each selecting 2,000 chained models by one tag",
            members: 20,
            named_terms: 0,
            models: 2_000,
            expected_lines: 2_001,
            expected_work: (40, 80_000, 20),
        },
        LargeOverlapTestCase {
            description: "2 members each also naming the 200 deepest of 2,000 chained models as separate terms",
            members: 2,
            named_terms: 200,
            models: 2_000,
            expected_lines: 2_001,
            expected_work: (404, 8_400, 2),
        },
    ];
    for test_case in test_cases {
        let names: Vec<String> = (0..test_case.models)
            .map(|index| format!("model_{index:05}"))
            .collect();
        let resources: Vec<GraphResource> = names
            .iter()
            .enumerate()
            .map(|(index, name)| GraphResource {
                key: key(&("model", name.as_str())),
                deps: index
                    .checked_sub(1)
                    .map(|previous| key(&("model", names[previous].as_str())))
                    .into_iter()
                    .collect(),
                tags: vec!["shared".to_owned()],
                folder: Some("marts".to_owned()),
            })
            .collect();
        let graph: ProjectGraph = build_project_graph(&resources);
        let python = PythonSelectionGraph::default();
        let sql = SqlSelectionGraph {
            graph: &graph,
            sources: &[],
            loads: &[],
            allow_warehouse_round_trips: false,
        };
        let members: Vec<(String, Vec<String>, Vec<String>)> = (0..test_case.members)
            .map(|index| {
                (
                    format!("job_{index:02}"),
                    std::iter::once("tag:shared".to_owned())
                        .chain(
                            names[test_case.models - test_case.named_terms..]
                                .iter()
                                .cloned(),
                        )
                        .collect(),
                    Vec::new(),
                )
            })
            .collect();

        OVERLAP_WORK.with(|work| work.set((0, 0, 0)));
        let message = group_member_overlaps((sql, &python), "nightly", &members, &BTreeMap::new());
        let work: (usize, usize, usize) = OVERLAP_WORK.with(std::cell::Cell::get);

        assert_eq!(
            message.map(|message| message.lines().count()),
            Some(test_case.expected_lines),
            "{}",
            test_case.description
        );
        assert_eq!(
            work, test_case.expected_work,
            "{}: each member and each of its terms is selected once, never once per shared node, and only members validate the project",
            test_case.description
        );
    }
}
