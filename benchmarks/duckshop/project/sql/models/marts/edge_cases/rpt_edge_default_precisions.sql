MODEL (
  description """
    Gateway callback times under a contract that spells each type's default precision the other way
    round from the staging model it reads
  """,
  tags [edge_case],
  contract enforced,
  columns (
    callback_id (type VARCHAR, nullable false, audits [not_null, unique]),
    event_at_ns (type TIMESTAMP_NTZ),
    local_wall_time (type TIMESTAMP_NTZ(9)),
    event_at (type TIMESTAMP_TZ(9)),
  ),
);

WITH final AS (
  SELECT
    c.callback_id,
    c.event_at_ns,
    c.local_wall_time,
    c.event_at
  FROM __ref("stg_edge_gateway_callbacks") AS c
)

SELECT callback_id, event_at_ns, local_wall_time, event_at
FROM final
