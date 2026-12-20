-- Each mirrored state-history row's record hash, so a location's reconcile sends hashes and uploads only the rows
-- the server lacks. Rows stored before this have none, and a reconcile treats them as missing and uploads them once.
ALTER TABLE {prefix}warehouse_fingerprints ADD COLUMN record_hash TEXT;

ALTER TABLE {prefix}warehouse_freshness ADD COLUMN record_hash TEXT;

ALTER TABLE {prefix}warehouse_audit_results ADD COLUMN record_hash TEXT;

ALTER TABLE {prefix}warehouse_janitor_events ADD COLUMN record_hash TEXT;

ALTER TABLE {prefix}warehouse_migrations ADD COLUMN record_hash TEXT;

ALTER TABLE {prefix}warehouse_old_name_views ADD COLUMN record_hash TEXT;

ALTER TABLE {prefix}warehouse_microbatches ADD COLUMN record_hash TEXT;

ALTER TABLE {prefix}warehouse_column_migrations ADD COLUMN record_hash TEXT;

ALTER TABLE {prefix}warehouse_node_results ADD COLUMN record_hash TEXT;

ALTER TABLE {prefix}warehouse_consumption ADD COLUMN record_hash TEXT;

ALTER TABLE {prefix}warehouse_observations ADD COLUMN record_hash TEXT;

ALTER TABLE {prefix}warehouse_resource_costs ADD COLUMN record_hash TEXT;

-- The change token a location read for each state table after its last complete read, kept here so a restarted
-- location still skips tables that haven't changed. A state location without a database has '' as its database.
CREATE TABLE {prefix}warehouse_scan_tokens (
    location_id {uuid} NOT NULL REFERENCES {prefix}locations(location_id),
    target TEXT NOT NULL,
    state_database TEXT NOT NULL,
    state_schema TEXT NOT NULL,
    kind TEXT NOT NULL,
    token TEXT NOT NULL,
    reconciled BOOLEAN NOT NULL,
    delivered BOOLEAN NOT NULL,
    mirrored BIGINT,
    recorded_at {time} NOT NULL,
    PRIMARY KEY (location_id, target, state_database, state_schema, kind)
);

-- A reconcile finds a namespace's rows by hash.
CREATE INDEX {prefix}warehouse_fingerprints_hash ON {prefix}warehouse_fingerprints(location_id, target, record_hash);
CREATE INDEX {prefix}warehouse_freshness_hash ON {prefix}warehouse_freshness(location_id, target, record_hash);
CREATE INDEX {prefix}warehouse_audit_results_hash ON {prefix}warehouse_audit_results(location_id, target, record_hash);
CREATE INDEX {prefix}warehouse_janitor_events_hash ON {prefix}warehouse_janitor_events(location_id, target, record_hash);
CREATE INDEX {prefix}warehouse_migrations_hash ON {prefix}warehouse_migrations(location_id, target, record_hash);
CREATE INDEX {prefix}warehouse_old_name_views_hash ON {prefix}warehouse_old_name_views(location_id, target, record_hash);
CREATE INDEX {prefix}warehouse_microbatches_hash ON {prefix}warehouse_microbatches(location_id, target, record_hash);
CREATE INDEX {prefix}warehouse_column_migrations_hash ON {prefix}warehouse_column_migrations(location_id, target, record_hash);
CREATE INDEX {prefix}warehouse_node_results_hash ON {prefix}warehouse_node_results(location_id, target, record_hash);
CREATE INDEX {prefix}warehouse_consumption_hash ON {prefix}warehouse_consumption(location_id, target, record_hash);
CREATE INDEX {prefix}warehouse_observations_hash ON {prefix}warehouse_observations(location_id, target, record_hash);
CREATE INDEX {prefix}warehouse_resource_costs_hash ON {prefix}warehouse_resource_costs(location_id, target, record_hash);
