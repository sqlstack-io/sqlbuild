MODEL (description "One row per event with its entity and whether it was active.");

SELECT 1 AS entity_id, TRUE AS is_active
UNION ALL
SELECT 1, FALSE
UNION ALL
SELECT 2, FALSE
