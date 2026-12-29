MODEL (description "Events ordered by every selected column, as the ALL keyword reads with no column named all.");

SELECT entity_id, event_id
FROM __ref("events")
ORDER BY ALL
