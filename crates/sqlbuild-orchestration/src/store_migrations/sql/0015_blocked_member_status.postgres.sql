-- A group member that failed nothing of its own and skipped nodes because another member's nodes
-- did not succeed ends `blocked`: run status allows it, and the terminal-run index covers it.
ALTER TABLE sqb_runs DROP CONSTRAINT sqb_runs_status_check;

ALTER TABLE sqb_runs ADD CONSTRAINT sqb_runs_status_check CHECK (status IN ('queued', 'launched', 'running', 'unresponsive', 'success', 'warn', 'failed', 'cancelled', 'skipped', 'blocked'));

DROP INDEX sqb_runs_terminal_cursor;

CREATE INDEX sqb_runs_terminal_cursor ON sqb_runs(location_id, target, job_key, last_event_storage_id)
WHERE status IN ('success', 'warn', 'failed', 'cancelled', 'skipped', 'blocked');
