AUDIT (
  name "edge_delivery_versions_appended_complete",
  severity error
);

-- Every version in the change log must be appended after every build, including the versions at
-- the earliest load time that a first build with an exclusive cursor reads.
WITH final AS (
  SELECT v.delivery_id
  FROM __ref("int_edge_delivery_update_versions") AS v
  EXCEPT
  SELECT a.delivery_id
  FROM __ref("int_edge_delivery_versions_appended") AS a
)

SELECT *
FROM final
