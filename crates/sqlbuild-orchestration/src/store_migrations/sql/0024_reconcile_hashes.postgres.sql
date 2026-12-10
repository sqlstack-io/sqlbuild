-- Each mirrored state-history row's record hash, so a location's reconcile sends hashes and uploads only the rows
-- the server lacks. Rows stored before this have none; a reconcile treats them as missing and uploads them once.
ALTER TABLE sqb_warehouse_fingerprints ADD COLUMN record_hash TEXT;

ALTER TABLE sqb_warehouse_freshness ADD COLUMN record_hash TEXT;

ALTER TABLE sqb_warehouse_audit_results ADD COLUMN record_hash TEXT;

ALTER TABLE sqb_warehouse_janitor_events ADD COLUMN record_hash TEXT;

ALTER TABLE sqb_warehouse_migrations ADD COLUMN record_hash TEXT;

ALTER TABLE sqb_warehouse_old_name_views ADD COLUMN record_hash TEXT;

ALTER TABLE sqb_warehouse_microbatches ADD COLUMN record_hash TEXT;

ALTER TABLE sqb_warehouse_column_migrations ADD COLUMN record_hash TEXT;

ALTER TABLE sqb_warehouse_node_results ADD COLUMN record_hash TEXT;

ALTER TABLE sqb_warehouse_consumption ADD COLUMN record_hash TEXT;

ALTER TABLE sqb_warehouse_observations ADD COLUMN record_hash TEXT;

ALTER TABLE sqb_warehouse_resource_costs ADD COLUMN record_hash TEXT;

-- The change token a location read for each state table after its last complete read, kept here so a restarted
-- location still skips tables that haven't changed. A state location without a database has '' as its database.
CREATE TABLE sqb_warehouse_scan_tokens (
    location_id {uuid} NOT NULL REFERENCES sqb_locations(location_id),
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
