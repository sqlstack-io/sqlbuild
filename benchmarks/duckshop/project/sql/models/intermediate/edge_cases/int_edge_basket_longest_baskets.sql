MODEL (
  description """
    The two baskets with the most lines, ranked by ORDER BY line_no DESC LIMIT 2, where line_no
    names the MAX(line_no) output and not the ungrouped input column it shares a name with
  """,
  tags [edge_case],
  columns (
    basket_id (type VARCHAR, nullable false, audits [not_null, unique]),
    line_no (type NUMBER(38, 0)),
  ),
);

WITH longest AS (
  SELECT
    l.basket_id,
    MAX(l.line_no) AS line_no
  FROM __ref("stg_edge_basket_lines") AS l
  GROUP BY
    l.basket_id
  ORDER BY
    line_no DESC
  LIMIT 2
),

final AS (
  SELECT
    g.basket_id::VARCHAR AS basket_id,
    g.line_no::NUMBER(38, 0) AS line_no
  FROM longest AS g
)

SELECT *
FROM final
