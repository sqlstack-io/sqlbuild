MODEL (description "Staged items stored as items too, so a deferred target holds two relations named items.", materialized table, alias "items", schema "main_staging");

SELECT id + 1 AS id FROM __ref("raw_items") WHERE id < 3
