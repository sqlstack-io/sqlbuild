//! A job group whose members build the same node is refused, naming every such node and the terms that select it.

use std::collections::BTreeMap;

use crate::assembly::project::types::ObjectKey;
use crate::graph::main::build_project_graph::build_project_graph;
use crate::graph::models::{GraphResource, ProjectGraph};
use crate::python_selection::constants::OVERLAP_HINT;
use crate::python_selection::main::group_member_overlaps::group_member_overlaps;
use crate::python_selection::models::{
    PythonSelectionGraph, PythonSelectionNode, SqlSelectionGraph,
};
use crate::python_selection::tests::test_types::GroupOverlapTestCase;

fn key(kind: &str, name: &str) -> ObjectKey {
    (kind.to_owned(), name.to_owned())
}

fn resource(
    (kind, name): (&str, &str),
    deps: &[(&str, &str)],
    tags: &[&str],
    folder: Option<&str>,
) -> GraphResource {
    GraphResource {
        key: key(kind, name),
        deps: deps.iter().map(|(kind, name)| key(kind, name)).collect(),
        tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
        folder: folder.map(str::to_owned),
    }
}

/// Orders and customers marts over a seed, a managed and an unmanaged source, and a shared function.
fn shop_graph() -> ProjectGraph {
    build_project_graph(&[
        resource(("seed", "regions"), &[], &[], None),
        resource(("source", "raw_orders"), &[], &[], None),
        resource(("source", "raw_customers"), &[], &[], None),
        resource(("udf", "normalize_email"), &[], &[], None),
        resource(
            ("model", "stg_orders"),
            &[("source", "raw_orders")],
            &["orders"],
            Some("staging"),
        ),
        resource(
            ("model", "orders"),
            &[
                ("model", "stg_orders"),
                ("seed", "regions"),
                ("source", "raw_customers"),
                ("udf", "normalize_email"),
            ],
            &["orders"],
            Some("marts"),
        ),
        resource(
            ("model", "customers"),
            &[
                ("source", "raw_customers"),
                ("seed", "regions"),
                ("udf", "normalize_email"),
            ],
            &["customers"],
            Some("marts"),
        ),
        resource(
            ("model", "revenue"),
            &[("model", "orders")],
            &["finance", "orders"],
            Some("marts"),
        ),
    ])
}

/// The loader that fills `raw_orders`.
fn shop_python_graph() -> PythonSelectionGraph {
    PythonSelectionGraph {
        nodes: vec![PythonSelectionNode {
            name: "raw_orders".to_owned(),
            kind: "loader".to_owned(),
            sql_deps: Vec::new(),
        }],
        upstream: vec![("raw_orders".to_owned(), Vec::new())],
        downstream: vec![("raw_orders".to_owned(), Vec::new())],
        tags: Vec::new(),
        paths: vec![("raw_orders".to_owned(), "python/nodes/loaders".to_owned())],
    }
}

fn owned(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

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
            ]),
        },
    ];
    let graph: ProjectGraph = shop_graph();
    let python: PythonSelectionGraph = shop_python_graph();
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

        let expected: Option<String> = test_case.expected_lines.map(|lines| {
            [owned(lines), vec![OVERLAP_HINT.to_owned()]]
                .concat()
                .join("\n")
        });
        assert_eq!(message, expected, "{}", test_case.description);
    }
}
