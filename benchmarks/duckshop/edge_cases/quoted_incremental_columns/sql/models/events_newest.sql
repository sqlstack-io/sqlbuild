MODEL (
  description 'Events with a region code, merged by id keeping the newest row of a key.',
  materialized incremental,
  incremental_strategy merge,
  unique_key [id],
  newest_by [event_date],
);

SELECT e.id, 0 AS "country code", e.event_date FROM __source("raw_events") AS e
