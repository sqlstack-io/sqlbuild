MODEL (description "Whether each entity was always active.");

SELECT entity_id, logical_and(is_active) AS always_active
FROM __ref("events")
GROUP BY entity_id
