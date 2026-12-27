MODEL (
  description """
    One row per partner payload message with how many items it is short of the largest payload, a
    scalar subquery beside ARRAY_SIZE of a path into a VARIANT
  """,
  tags [edge_case],
  columns (
    message_id (type VARCHAR, nullable false, audits [not_null, unique]),
    item_count (type INT),
    items_short_of_largest (type INT),
  ),
);

WITH payloads AS (
  SELECT
    s.message_id,
    s.payload
  FROM __ref("stg_edge_partner_payloads") AS s
),

final AS (
  SELECT
    p.message_id,
    ARRAY_SIZE(p.payload:items)::INT AS item_count,
    (
      (
        SELECT MAX(ARRAY_SIZE(l.payload:items))
        FROM payloads AS l
      )
      - ARRAY_SIZE(p.payload:items)
    )::INT AS items_short_of_largest
  FROM payloads AS p
)

SELECT *
FROM final
