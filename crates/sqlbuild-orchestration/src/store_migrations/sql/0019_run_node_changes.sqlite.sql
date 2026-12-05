-- The storage ID of the run event that last changed a node row, and of the one that last set a run's
-- node rows: queued, extended, narrowed or frozen again on a newer version. A run page reads only the
-- rows changed since the version it holds. Rows stored before this have neither, and stay as read.
ALTER TABLE sqb_run_nodes ADD COLUMN changed_storage_id BIGINT;

ALTER TABLE sqb_runs ADD COLUMN node_set_storage_id BIGINT;

CREATE INDEX IF NOT EXISTS sqb_run_nodes_changed ON sqb_run_nodes(run_id, changed_storage_id) WHERE changed_storage_id IS NOT NULL;
