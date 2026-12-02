MODEL (
  description """
    Version history of each ledger line's exchange rate, under an enforced contract that declares
    the synonyms DOUBLE and DATETIME for columns the warehouse lists as FLOAT and TIMESTAMP_NTZ, so
    the snapshot's listed types are checked against the contract as compile checks them
  """,
  tags [edge_case],
  materialized snapshot,
  contract enforced,
  unique_key [entry_id],
  snapshot_strategy timestamp,
  updated_at rate_changed,
  columns (
    entry_id (type VARCHAR, nullable false, audits [not_null]),
    fx_rate (type DOUBLE),
    rate_changed (type DATETIME, nullable false),
  ),
);

WITH entries AS (
  SELECT *
  FROM __ref("stg_edge_ledger_entries")
),

final AS (
  SELECT
    e.entry_id,
    e.fx_rate,
    e.changed_at AS rate_changed
  FROM entries AS e
  WHERE e.changed_at IS NOT NULL
)

SELECT *
FROM final
