-- A run's request records whether it rewrites history, so the core schema keeps no SQLBuild-only run column.
UPDATE {prefix}runs SET request_json = jsonb_set(request_json, '{rewrite_history}', 'true'::jsonb) WHERE rewrite_history;
ALTER TABLE {prefix}runs DROP COLUMN rewrite_history;
