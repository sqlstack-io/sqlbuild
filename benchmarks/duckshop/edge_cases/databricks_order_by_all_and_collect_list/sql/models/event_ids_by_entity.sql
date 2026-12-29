MODEL (description "Each entity's event IDs collected into one list.");

SELECT entity_id, collect_list(event_id) AS event_ids
FROM __ref("events")
GROUP BY entity_id
