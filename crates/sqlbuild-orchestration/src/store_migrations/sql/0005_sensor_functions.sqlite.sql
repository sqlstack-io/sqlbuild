-- Sensors are decorated functions that choose their own jobs: a sensor trigger stores no job,
-- ticks record the event they were called with, and source events a sensor handled are kept.
-- Sensors published before this version stay hidden until their location publishes again,
-- and their earlier tick history and pending location work, in the old shape, are dropped.
-- After these statements, the migration's Rust step removes those sensors from each stored
-- snapshot `triggers` document, so older snapshots still decode and their jobs still run.
CREATE TABLE {prefix}triggers_v2 (
    trigger_id {uuid} PRIMARY KEY,
    location_id {uuid} NOT NULL REFERENCES {prefix}locations(location_id),
    target TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('schedule', 'sensor')),
    name TEXT NOT NULL,
    job_key TEXT,
    definition_json {json} NOT NULL,
    snapshot_id {uuid} NOT NULL REFERENCES {prefix}snapshots(snapshot_id),
    removed_in_snapshot_id {uuid} REFERENCES {prefix}snapshots(snapshot_id),
    UNIQUE (location_id, target, kind, name)
);

INSERT INTO {prefix}triggers_v2 (trigger_id, location_id, target, kind, name, job_key, definition_json, snapshot_id, removed_in_snapshot_id) SELECT trigger_id, location_id, target, kind, name, job_key, definition_json, snapshot_id, removed_in_snapshot_id FROM {prefix}triggers;

DROP TABLE {prefix}triggers;

ALTER TABLE {prefix}triggers_v2 RENAME TO {prefix}triggers;

CREATE INDEX IF NOT EXISTS {prefix}triggers_snapshot ON {prefix}triggers(snapshot_id);

CREATE INDEX IF NOT EXISTS {prefix}triggers_removed ON {prefix}triggers(removed_in_snapshot_id) WHERE removed_in_snapshot_id IS NOT NULL;

UPDATE {prefix}triggers SET job_key = NULL, removed_in_snapshot_id = COALESCE(removed_in_snapshot_id, snapshot_id), definition_json = json_set(json_remove(definition_json, '$.job_key', '$.when'), '$.function', name, '$.code_hash', 'unpublished', '$.timeout_seconds', 60) WHERE kind = 'sensor';

DELETE FROM {prefix}location_work WHERE json_extract(request_json, '$.work.kind') = 'evaluate_sensor';

DROP TABLE {prefix}sensor_evaluation_events;

CREATE TABLE {prefix}sensor_evaluation_events (
    event_id {uuid} PRIMARY KEY,
    evaluation_id {uuid} NOT NULL,
    trigger_id {uuid} NOT NULL REFERENCES {prefix}triggers(trigger_id),
    phase TEXT NOT NULL CHECK (phase IN ('requested', 'completed', 'failed', 'timed_out', 'abandoned')),
    occurred_at {time} NOT NULL,
    fact_json {json} NOT NULL,
    subject_event_id TEXT,
    UNIQUE (evaluation_id, phase)
);

CREATE INDEX {prefix}sensor_evaluation_history ON {prefix}sensor_evaluation_events(trigger_id, phase, occurred_at, evaluation_id);

CREATE INDEX {prefix}sensor_evaluation_expiry ON {prefix}sensor_evaluation_events(occurred_at);

CREATE INDEX {prefix}sensor_evaluation_subject ON {prefix}sensor_evaluation_events(trigger_id, subject_event_id) WHERE subject_event_id IS NOT NULL;

CREATE TABLE IF NOT EXISTS {prefix}sensor_deliveries (
    trigger_id {uuid} NOT NULL REFERENCES {prefix}triggers(trigger_id),
    event_id TEXT NOT NULL,
    PRIMARY KEY (trigger_id, event_id)
);

-- A sensor's run key is unique per job it requests, so two jobs can share one.
CREATE TABLE {prefix}run_requests_v2 (
    trigger_id {uuid} NOT NULL REFERENCES {prefix}triggers(trigger_id),
    job_key TEXT NOT NULL,
    run_key TEXT NOT NULL,
    evaluation_id {uuid} NOT NULL,
    run_id {uuid} NOT NULL REFERENCES {prefix}runs(run_id),
    PRIMARY KEY (trigger_id, job_key, run_key)
);

INSERT INTO {prefix}run_requests_v2 (trigger_id, job_key, run_key, evaluation_id, run_id) SELECT q.trigger_id, COALESCE(r.job_key, ''), q.run_key, q.evaluation_id, q.run_id FROM {prefix}run_requests q JOIN {prefix}runs r ON r.run_id = q.run_id;

DROP TABLE {prefix}run_requests;

ALTER TABLE {prefix}run_requests_v2 RENAME TO {prefix}run_requests;

CREATE INDEX IF NOT EXISTS {prefix}run_requests_run ON {prefix}run_requests(run_id);
