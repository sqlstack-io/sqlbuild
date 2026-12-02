-- A run page reads a run's statement events stored after a cursor, and the names of their
-- resources, from these indexes alone instead of passing over every event of the run.
-- IF NOT EXISTS skips an index an operator pre-built. On a large Recall history, pre-build them
-- with CREATE INDEX CONCURRENTLY IF NOT EXISTS to keep runs reporting while the server upgrades.
CREATE INDEX IF NOT EXISTS recall_events_invocation_statements ON recall_events(invocation_id, storage_id, statement_id, event_type) WHERE statement_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS recall_events_invocation_resources ON recall_events(invocation_id, resource_id, resource_name, resource_kind) WHERE resource_name IS NOT NULL;
