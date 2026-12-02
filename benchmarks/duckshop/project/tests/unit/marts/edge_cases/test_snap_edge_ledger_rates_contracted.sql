TEST (name "snap_edge_ledger_rates_contracted__keeps_rates_of_timed_lines");

WITH __ref__stg_edge_ledger_entries AS (
  SELECT
    'LE-1' AS entry_id,
    1.25::FLOAT AS fx_rate,
    '2026-03-01 10:00:00'::TIMESTAMP_NTZ AS changed_at
  UNION ALL
  SELECT
    'LE-2' AS entry_id,
    CAST(NULL AS FLOAT) AS fx_rate,
    '2026-03-02 11:30:00'::TIMESTAMP_NTZ AS changed_at
  UNION ALL
  SELECT
    'LE-3' AS entry_id,
    0.5::FLOAT AS fx_rate,
    CAST(NULL AS TIMESTAMP_NTZ) AS changed_at
),

__expected__snap_edge_ledger_rates_contracted AS (
  SELECT
    'LE-1' AS entry_id,
    1.25::FLOAT AS fx_rate,
    '2026-03-01 10:00:00'::TIMESTAMP_NTZ AS rate_changed
  UNION ALL
  SELECT
    'LE-2' AS entry_id,
    CAST(NULL AS FLOAT) AS fx_rate,
    '2026-03-02 11:30:00'::TIMESTAMP_NTZ AS rate_changed
)
