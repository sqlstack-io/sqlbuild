MODEL (description "Whether each entity was ever active.");

SELECT entity_id, logical_or(is_active) AS ever_active
FROM __ref("events")
GROUP BY entity_id
