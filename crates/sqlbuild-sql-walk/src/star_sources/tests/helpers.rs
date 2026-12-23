/// Twenty star CTEs, each reading the one before it twice through UNION ALL, over a join of two tables.
pub(super) fn twenty_level_star_chain() -> String {
    let ctes: Vec<String> = (1..=20)
        .map(|level| {
            format!(
                "c{level} AS (SELECT * FROM c{previous} UNION ALL SELECT * FROM c{previous})",
                previous = level - 1
            )
        })
        .collect();
    format!(
        "WITH c0 AS (SELECT * FROM raw_orders AS o JOIN raw_customers AS c USING (customer_id)), {} SELECT * FROM c20",
        ctes.join(", ")
    )
}

/// One star CTE that both branches of a UNION ALL read.
pub(super) fn cte_read_by_both_branches() -> String {
    "WITH c0 AS (SELECT * FROM raw_orders) SELECT * FROM c0 UNION ALL SELECT * FROM c0".to_owned()
}
