AUDIT (
  name "edge_delivery_status_versions_follow_on",
  severity error
);

-- The two delivery status snapshots whose first versions start away from the default: once a
-- shipment's version closes, its next version starts where it closed. The run-dated snapshot
-- closes and reopens on the same load day. The checked snapshot closes at the run time, but its
-- first version made `valid_from` a DATE, so the next version starts on the run's day (or the
-- next day, for a run that crosses midnight); a start on a load day is far outside that.
-- Neither snapshot invalidates hard deletes, so every closed version has a successor.
WITH run_dated AS (
  SELECT
    r.shipment_id,
    r.valid_from,
    r.valid_to
  FROM __ref("snap_edge_delivery_status_run_dated") AS r
),

checked AS (
  SELECT
    c.shipment_id,
    c.valid_from,
    c.valid_to
  FROM __ref("snap_edge_delivery_status_checked") AS c
),

final AS (
  SELECT
    'snap_edge_delivery_status_run_dated' AS snapshot_name,
    closed.shipment_id
  FROM run_dated AS closed
  WHERE
    closed.valid_to IS NOT NULL
    AND NOT EXISTS (
      SELECT 1
      FROM run_dated AS later
      WHERE later.shipment_id = closed.shipment_id AND later.valid_from = closed.valid_to
    )
  UNION ALL
  SELECT
    'snap_edge_delivery_status_checked' AS snapshot_name,
    closed.shipment_id
  FROM checked AS closed
  WHERE
    closed.valid_to IS NOT NULL
    AND NOT EXISTS (
      SELECT 1
      FROM checked AS later
      WHERE
        later.shipment_id = closed.shipment_id
        AND CAST(later.valid_from AS DATE)
        BETWEEN CAST(closed.valid_to AS DATE) AND DATEADD(DAY, 1, CAST(closed.valid_to AS DATE))
    )
)

SELECT *
FROM final
