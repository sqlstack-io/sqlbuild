//! A SQLBabel bump that changes how a listed type normalizes or casts shows up here, line by line.

use crate::analysis_route::tests::helpers::sqlbabel_snapshot_changes;
use crate::analysis_route::tests::test_types::SqlbabelSnapshotTestCase;

#[test]
fn given_listed_types_when_reading_them_through_sqlbabel_then_each_line_is_the_accepted_one()
-> Result<(), String> {
    let test_cases = [SqlbabelSnapshotTestCase {
        description: "every listed type in its dialect, normalized and cast",
        types: "src/analysis_route/tests/fixtures/sqlbabel_snapshot_types.tsv",
        accepted: "src/analysis_route/tests/fixtures/sqlbabel_snapshot_accepted.tsv",
        expected_changes: &[],
    }];

    for test_case in test_cases {
        let changes: Vec<String> = sqlbabel_snapshot_changes(test_case.types, test_case.accepted)?;
        assert_eq!(
            changes,
            test_case.expected_changes,
            "{}: {} lines changed; give each a reason, then accept them with \
             `make accept-sqlbabel-snapshot` and commit the diff of {}:\n{}",
            test_case.description,
            changes.len(),
            test_case.accepted,
            changes.concat()
        );
    }
    Ok(())
}
