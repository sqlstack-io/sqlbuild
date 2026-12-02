use crate::effective::_helpers::entries::lookup;
use crate::effective::main::connection_key_source::connection_key_source;
use crate::effective::main::effective_connection::effective_connection;
use crate::effective::models::{ConnectionLayers, ConnectionSource};
use crate::effective::tests::helpers::entries;
use crate::effective::tests::test_types::ConnectionKeySourceTestCase;

#[test]
fn given_every_connection_layer_when_finding_a_keys_source_then_it_names_the_layer_whose_value_the_merge_keeps()
 {
    let layers: ConnectionLayers<&str, i64> = ConnectionLayers {
        // Each key is also set in every layer below the one that wins, so the order the layers are
        // checked in decides every answer.
        project: entries(&[
            ("account", 1),
            ("role", 1),
            ("warehouse", 1),
            ("database", 1),
            ("user", 1),
        ]),
        target: Some((Some("main"), entries(&[("database", 4), ("user", 4)]))),
        project_named: vec![(
            "main",
            entries(&[("role", 2), ("warehouse", 2), ("database", 2), ("user", 2)]),
        )],
        local_named: vec![(
            "main",
            entries(&[("warehouse", 3), ("database", 3), ("user", 3)]),
        )],
        local: entries(&[("user", 9)]),
    };
    let test_cases = [
        ConnectionKeySourceTestCase {
            description: "only the project's [connection] sets it",
            key: "account",
            expected_source: Some((ConnectionSource::Project, 1)),
        },
        ConnectionKeySourceTestCase {
            description: "the project's named connection overrides the project's [connection]",
            key: "role",
            expected_source: Some((ConnectionSource::ProjectNamed(&"main"), 2)),
        },
        ConnectionKeySourceTestCase {
            description: "the local named connection overrides the project's",
            key: "warehouse",
            expected_source: Some((ConnectionSource::LocalNamed(&"main"), 3)),
        },
        ConnectionKeySourceTestCase {
            description: "the target's own connection overrides every named one",
            key: "database",
            expected_source: Some((ConnectionSource::Target, 4)),
        },
        ConnectionKeySourceTestCase {
            description: "the local [connection] overrides everything",
            key: "user",
            expected_source: Some((ConnectionSource::Local, 9)),
        },
        ConnectionKeySourceTestCase {
            description: "no layer sets it",
            key: "schema",
            expected_source: None,
        },
    ];
    let merged = effective_connection(layers.clone()).expect("the named connection exists");
    for test_case in test_cases {
        let found = connection_key_source(&layers, &test_case.key);
        assert_eq!(
            found
                .as_ref()
                .map(|(source, value)| (source.clone(), **value)),
            test_case.expected_source,
            "{}",
            test_case.description
        );
        assert_eq!(
            found.map(|(_, value)| *value),
            lookup(&merged, &test_case.key).copied(),
            "{}: the source's value is the merged value",
            test_case.description
        );
    }
}
