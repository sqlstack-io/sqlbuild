MODEL (description "One row per event with its entity, event ID and a column named all.");

SELECT 1 AS entity_id, 10 AS event_id, 3 AS `all`
UNION ALL
SELECT 2, 20, 1
