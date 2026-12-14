MODEL (
  description """
    One row per edge-case basket line with two project variables, the reporting currency and the
    lookup customer. edge_job_variables_job sets both, so a build naming the job with --vars for
    one keeps the job's value of the other
  """,
  tags [edge_case],
  columns (
    line_id (type VARCHAR, nullable false, audits [not_null, unique]),
    currency (type VARCHAR),
    customer_id (type VARCHAR),
  ),
);

WITH lines AS (
  SELECT l.line_id
  FROM __ref("stg_edge_basket_lines") AS l
),

final AS (
  SELECT
    l.line_id,
    '@@reporting_currency'::VARCHAR AS currency,
    '@@lookup_customer_id'::VARCHAR AS customer_id
  FROM lines AS l
)

SELECT *
FROM final
