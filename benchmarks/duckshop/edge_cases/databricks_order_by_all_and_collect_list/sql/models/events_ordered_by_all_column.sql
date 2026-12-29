MODEL (description "Entities ordered by the column named all, which wins over the ALL keyword.");

SELECT entity_id
FROM __ref("events_with_all")
ORDER BY ALL
