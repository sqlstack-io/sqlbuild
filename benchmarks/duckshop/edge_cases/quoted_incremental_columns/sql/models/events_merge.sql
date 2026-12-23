MODEL (
  description 'Events with a region code, merged by id.',
  materialized incremental,
  incremental_strategy merge,
  unique_key [id],
);

SELECT e.id, 0 AS "country code", e.event_date FROM __source("raw_events") AS e
