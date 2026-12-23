use std::collections::HashSet;

use sqlbabel_semantics::dialects::constants::DUCKDB;
use sqlbabel_syntax::Expression;
use sqlbabel_syntax_duckdb::parse_strict;

use crate::star_sources::_helpers::stars::query_stars;
use crate::star_sources::models::StarWalk;

#[test]
fn given_a_star_cte_each_level_reads_twice_when_walking_then_each_body_is_walked_once() {
    let levels: usize = 20;
    let ctes: Vec<String> = (1..=levels)
        .map(|level| {
            format!(
                "c{level} AS (SELECT * FROM c{previous} UNION ALL SELECT * FROM c{previous})",
                previous = level - 1
            )
        })
        .collect();
    let sql: String = format!(
        "WITH c0 AS (SELECT * FROM raw_orders AS o JOIN raw_customers AS c USING (customer_id)), {} SELECT * FROM c{levels}",
        ctes.join(", ")
    );
    let statement: Expression = parse_strict(&sql)
        .ok()
        .and_then(|parsed| parsed.statements.into_iter().next())
        .expect("the star CTE chain parses");
    let mut walk: StarWalk = StarWalk {
        profile: &DUCKDB,
        names: Vec::new(),
        walked: HashSet::new(),
    };

    query_stars(&statement, &[], &mut walk);

    assert_eq!(walk.names, ["raw_orders", "raw_customers"]);
}
