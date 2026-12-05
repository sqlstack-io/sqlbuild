SCENARIO (
  description """
    The channel service level seed is not mocked, so the scenario reads its project file: yes and
    no become booleans, the empty day count is NULL, and the quoted note keeps its comma
  """,
  tags ["edge_case"],
);

WITH __ref__stg_edge_ledger_entries AS (
  SELECT
    v.entry_id,
    v.channel,
    v.quantity::NUMBER(38, 0) AS quantity
  FROM VALUES
    ('LE-01', 'web', 2),
    ('LE-02', 'app', 1),
    ('LE-03', 'partner', 5),
    ('LE-04', 'phone', 3) AS v(entry_id, channel, quantity)
),

__expected__rpt_edge_channel_service_levels AS (
  SELECT
    v.entry_id,
    v.channel,
    v.quantity::NUMBER(38, 0) AS quantity,
    v.max_days::INT AS max_days,
    v.surcharge::NUMBER(6, 2) AS surcharge,
    v.tracked::BOOLEAN AS tracked,
    v.effective_on::DATE AS effective_on,
    v.note::VARCHAR AS note
  FROM VALUES
    ('LE-01', 'web', 2, 2, 0.00, TRUE, '2026-01-01', NULL),
    ('LE-02', 'app', 1, 3, 0.50, TRUE, '2026-01-01', 'app only'),
    ('LE-03', 'partner', 5, NULL, 1.25, FALSE, '2026-02-15', 'per partner, see contract'),
    ('LE-04', 'phone', 3, NULL, NULL, NULL, NULL, NULL)
    AS v(entry_id, channel, quantity, max_days, surcharge, tracked, effective_on, note)
)

SELECT 1
