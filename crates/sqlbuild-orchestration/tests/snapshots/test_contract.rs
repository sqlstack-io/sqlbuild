use crate::snapshots::tests::helpers::{
    model_node, published_change_rows, python_node, snapshot_contract,
    sqlite_failed_publish_and_schema_floor, unidentified_asset,
};
use crate::snapshots::tests::test_types::{CodeChangeTestCase, RecoveryTestCase, SnapshotTestCase};
use crate::store::tests::store_helpers::run;
use crate::store::tests::store_test_types::Backend;

#[test]
fn given_control_store_when_snapshots_publish_then_generations_sources_and_changes_are_consistent()
{
    let test_cases = [
        SnapshotTestCase {
            description: "SQLite snapshot publication",
            backend: Backend::Sqlite,
            expected_generation: 7,
        },
        SnapshotTestCase {
            description: "PostgreSQL snapshot publication",
            backend: Backend::Postgres,
            expected_generation: 7,
        },
    ];
    for test_case in test_cases {
        let Some(observed) = run(snapshot_contract(test_case.backend)) else {
            continue;
        };
        assert_eq!(
            observed, test_case.expected_generation,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_sqlite_when_a_publish_fails_then_last_good_snapshot_survives_and_schema_drift_is_rejected()
{
    let test_cases = [RecoveryTestCase {
        description: "atomic rollback and recovery",
        expected_generation: 2,
    }];
    for test_case in test_cases {
        let observed = run(sqlite_failed_publish_and_schema_floor());
        assert_eq!(
            observed, test_case.expected_generation,
            "{}",
            test_case.description
        );
    }
}

#[test]
fn given_python_nodes_when_only_their_code_changes_then_the_change_is_code_and_names_each_module() {
    let base: &[(&str, &str)] = &[("python/daily.py", "d1"), ("python/consts.py", "c1")];
    let edited: &[(&str, &str)] = &[("python/daily.py", "d1"), ("python/consts.py", "c2")];
    let test_cases = [
        CodeChangeTestCase {
            description: "a shared imported module changes: both nodes are code changes, the module is named once",
            before: vec![
                ("asset:daily", python_node("asset", &[], base)),
                ("check:daily", python_node("check", &[], base)),
            ],
            after: vec![
                ("asset:daily", python_node("asset", &[], edited)),
                ("check:daily", python_node("check", &[], edited)),
            ],
            expected_changes: &[
                ("asset:daily", "code_changed"),
                ("check:daily", "code_changed"),
                ("module:python/consts.py", "changed"),
            ],
        },
        CodeChangeTestCase {
            description: "a newly imported module is a code change that adds the module",
            before: vec![("loader:daily", python_node("loader", &[], base))],
            after: vec![(
                "loader:daily",
                python_node(
                    "loader",
                    &[],
                    &[
                        ("python/daily.py", "d1"),
                        ("python/consts.py", "c1"),
                        ("python/new.py", "n1"),
                    ],
                ),
            )],
            expected_changes: &[
                ("loader:daily", "code_changed"),
                ("module:python/new.py", "added"),
            ],
        },
        CodeChangeTestCase {
            description: "a module one node newly imports and another node's copy changes stays changed, whichever node sorts last",
            before: vec![
                ("asset:daily", python_node("asset", &[], base)),
                (
                    "check:daily",
                    python_node("check", &[], &[("python/daily.py", "d1")]),
                ),
            ],
            after: vec![
                ("asset:daily", python_node("asset", &[], edited)),
                ("check:daily", python_node("check", &[], edited)),
            ],
            expected_changes: &[
                ("asset:daily", "code_changed"),
                ("check:daily", "code_changed"),
                ("module:python/consts.py", "changed"),
            ],
        },
        CodeChangeTestCase {
            description: "decorator configuration changing with the code is a definition change",
            before: vec![("asset:daily", python_node("asset", &[], base))],
            after: vec![("asset:daily", python_node("asset", &["daily"], edited))],
            expected_changes: &[("asset:daily", "changed")],
        },
        CodeChangeTestCase {
            description: "a model is never a code change, even when only its SQL and identity change",
            before: vec![("customers", model_node("m1", "select 1"))],
            after: vec![("customers", model_node("m2", "select 2"))],
            expected_changes: &[("customers", "changed")],
        },
        CodeChangeTestCase {
            description: "the first publish that records a code identity is a definition change",
            before: vec![("asset:daily", unidentified_asset())],
            after: vec![("asset:daily", python_node("asset", &[], base))],
            expected_changes: &[("asset:daily", "changed")],
        },
    ];
    for test_case in test_cases {
        let rows = run(published_change_rows((test_case.before, test_case.after)));
        let observed: Vec<(&str, &str)> = rows
            .iter()
            .map(|(key, kind)| (key.as_str(), kind.as_str()))
            .collect();
        assert_eq!(
            observed, test_case.expected_changes,
            "{}",
            test_case.description
        );
    }
}
