MODEL (description "How many of each entity's events were active.");

SELECT entity_id, countif(is_active) AS active_events
FROM __ref("events")
GROUP BY entity_id
