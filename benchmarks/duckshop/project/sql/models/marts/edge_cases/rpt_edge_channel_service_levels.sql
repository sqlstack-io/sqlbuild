MODEL (
  description """
    One row per ledger line with its channel's service level, read from a seed whose file spells
    booleans as yes and no, leaves a day count empty and quotes a note holding a comma
  """,
  tags [edge_case],
  columns (
    entry_id (type VARCHAR, nullable false, audits [not_null, unique]),
    channel (type VARCHAR),
    quantity (type NUMBER(38, 0)),
    max_days (type INT),
    surcharge (type NUMBER(6, 2)),
    tracked (type BOOLEAN),
    effective_on (type DATE),
    note (type VARCHAR),
  ),
);

WITH lines AS (
  SELECT
    l.entry_id,
    l.channel,
    l.quantity
  FROM __ref("stg_edge_ledger_entries") AS l
),

levels AS (
  SELECT
    s.channel,
    s.max_days,
    s.surcharge,
    s.tracked,
    s.effective_on,
    s.note
  FROM __seed("edge_channel_service_levels") AS s
),

final AS (
  SELECT
    l.entry_id,
    l.channel,
    l.quantity,
    s.max_days,
    s.surcharge,
    s.tracked,
    s.effective_on,
    s.note
  FROM lines AS l
  LEFT JOIN levels AS s
    ON l.channel = s.channel
)

SELECT *
FROM final
