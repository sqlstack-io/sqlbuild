AUDIT (
  name "edge_delivered_updates_by_second_complete",
  severity error
);

-- Every delivered update in the change log must be merged after every build, the updates on the
-- newest delivery day included.
WITH final AS (
  SELECT v.delivery_id
  FROM __ref("int_edge_delivery_update_versions") AS v
  WHERE v.delivered_on IS NOT NULL
  EXCEPT
  SELECT d.delivery_id
  FROM __ref("int_edge_delivered_updates_by_second") AS d
)

SELECT *
FROM final
