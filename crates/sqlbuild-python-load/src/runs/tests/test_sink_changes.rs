use sqlload::schema_plan::models::{ColumnChange, Removal, TableKey};

use crate::runs::_helpers::tables::sink_change;
use crate::runs::models::SinkChange;
use crate::runs::tests::test_types::SinkChangeTestCase;

#[test]
fn given_a_change_sqlload_plans_for_a_sinks_table_when_splitting_it_then_its_change_name_and_detail_are_its_own()
 {
    let test_cases = [
        SinkChangeTestCase {
            description: "a dropped column has no detail",
            change: ColumnChange::Remove(Removal::Column("note".to_owned())),
            expected_change: ("drop column", "note", None),
        },
        SinkChangeTestCase {
            description: "a dropped index names the column it was on",
            change: ColumnChange::Remove(Removal::Index {
                name: "idx_note".to_owned(),
                column: "note".to_owned(),
            }),
            expected_change: ("drop index", "idx_note", Some("on note")),
        },
        SinkChangeTestCase {
            description: "a projection sorted by the column drops",
            change: ColumnChange::Remove(Removal::Projection {
                name: "by_note".to_owned(),
                column: "note".to_owned(),
                expression: false,
            }),
            expected_change: ("drop projection", "by_note", Some("sorted by note")),
        },
        SinkChangeTestCase {
            description: "a projection using the column in an expression drops, saying so",
            change: ColumnChange::Remove(Removal::Projection {
                name: "by_len".to_owned(),
                column: "note".to_owned(),
                expression: true,
            }),
            expected_change: (
                "drop projection",
                "by_len",
                Some("its query uses note in an expression SQLLoad doesn't rewrite"),
            ),
        },
        SinkChangeTestCase {
            description: "a projection that only lists the column is rebuilt without it",
            change: ColumnChange::Remove(Removal::RebuiltProjection {
                name: "by_c".to_owned(),
                column: "note".to_owned(),
                query: "SELECT c ORDER BY c".to_owned(),
            }),
            expected_change: ("rebuild projection", "by_c", Some("without note")),
        },
        SinkChangeTestCase {
            description: "a new sort key keeps the parentheses inside its old one",
            change: ColumnChange::Rekey {
                key: TableKey::Sort,
                from: "(note, k)".to_owned(),
                to: "k".to_owned(),
            },
            expected_change: ("new sort key", "k", Some("was (note, k)")),
        },
        SinkChangeTestCase {
            description: "a new partition key names the one it replaces",
            change: ColumnChange::Rekey {
                key: TableKey::Partition,
                from: "toYYYYMM(d)".to_owned(),
                to: "tuple()".to_owned(),
            },
            expected_change: ("new partition key", "tuple()", Some("was toYYYYMM(d)")),
        },
    ];
    for test_case in test_cases {
        let change: SinkChange = sink_change(&test_case.change);
        assert_eq!(
            (
                change.change.as_str(),
                change.name.as_str(),
                change.detail.as_deref()
            ),
            test_case.expected_change,
            "{}",
            test_case.description
        );
    }
}
