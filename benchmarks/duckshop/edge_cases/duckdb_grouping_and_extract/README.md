# DuckDB grouping modifiers and EXTRACT

`sales` holds three sales. `totals_by_cube`, `totals_by_rollup` and `totals_by_sets` total them with
`GROUP BY CUBE (region, product)`, `ROLLUP (region, product)` and
`GROUPING SETS ((region), (product), ())`, so a grouping key is NULL in the rows it does not group.
`sales_by_year` groups by `EXTRACT(year FROM sale_date)`, and `sales_by_full_name` reads its columns
as `main.sales.region` and `main.sales.amount`.

Every model compiles and builds. The CUBE has 8 rows, the ROLLUP 6 and the grouping sets 5, each with
a grand total of 60, and the years are 2024 with 10 and 2025 with 50. A grouped key traces to the
`sales` column it groups, a total to the `amount` it sums, and the year to `sale_date`. Compiled as
ClickHouse, the three grouping models trace the same way.
