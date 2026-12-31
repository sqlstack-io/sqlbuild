MODEL (description "One row per event with its entity and event ID.");

SELECT 1 AS entity_id, 10 AS event_id
UNION ALL
SELECT 1, 11
UNION ALL
SELECT 2, 20
