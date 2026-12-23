use std::collections::HashSet;

use sqlbabel_semantics::dialects::constants::DUCKDB;
use sqlbabel_syntax::Expression;
use sqlbabel_syntax_duckdb::parse_strict;

use crate::star_sources::_helpers::stars::query_stars;
use crate::star_sources::models::StarWalk;
use crate::star_sources::tests::helpers::{cte_read_by_both_branches, twenty_level_star_chain};
use crate::star_sources::tests::test_types::StarWalkTestCase;

#[test]
fn given_star_ctes_read_more_than_once_when_walking_then_each_body_is_walked_once() {
    let test_cases = [
        StarWalkTestCase {
            description: "twenty levels, each reading the level before it twice",
            sql: twenty_level_star_chain,
            expected_names: &["raw_orders", "raw_customers"],
        },
        StarWalkTestCase {
            description: "one CTE both branches of a UNION read",
            sql: cte_read_by_both_branches,
            expected_names: &["raw_orders"],
        },
    ];

    for test_case in test_cases {
        let statements: Vec<Expression> = parse_strict(&(test_case.sql)())
            .map(|parsed| parsed.statements)
            .unwrap_or_default();
        let walk: StarWalk = statements.iter().fold(
            StarWalk {
                profile: &DUCKDB,
                names: Vec::new(),
                walked: HashSet::new(),
            },
            |walk, statement| query_stars(statement, &[], walk),
        );

        assert_eq!(
            walk.names, test_case.expected_names,
            "{}",
            test_case.description
        );
    }
}
