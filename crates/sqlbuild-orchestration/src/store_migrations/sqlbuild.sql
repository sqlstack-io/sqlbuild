CREATE TABLE {prefix}changed_builds (
    location_id {uuid} NOT NULL REFERENCES {prefix}locations(location_id),
    target TEXT NOT NULL,
    generation BIGINT NOT NULL,
    reported_at {time} NOT NULL,
    report_json {json} NOT NULL,
    PRIMARY KEY (location_id, target)
);
CREATE TABLE {prefix}plan_diffs (
    request_id {uuid} NOT NULL REFERENCES {prefix}location_work(request_id),
    model TEXT NOT NULL,
    diff_json {json} NOT NULL,
    PRIMARY KEY (request_id, model)
);
CREATE TABLE {prefix}warehouse_freshness (
    event_id {uuid} PRIMARY KEY,
    location_id {uuid} NOT NULL REFERENCES {prefix}locations(location_id),
    target TEXT NOT NULL,
    observed_at {time} NOT NULL,
    record_json {json} NOT NULL,
    received_at {time} NOT NULL,
    state_database TEXT,
    state_schema TEXT,
    scan_id {uuid},
    record_hash TEXT
);
CREATE INDEX {prefix}warehouse_freshness_scope ON {prefix}warehouse_freshness (location_id, target, observed_at, event_id);
CREATE TABLE {prefix}warehouse_fingerprints (
    event_id {uuid} PRIMARY KEY,
    location_id {uuid} NOT NULL REFERENCES {prefix}locations(location_id),
    target TEXT NOT NULL,
    source_event_id TEXT NOT NULL,
    observed_at {time} NOT NULL,
    definition_text_hash TEXT NOT NULL REFERENCES {prefix}source_texts(text_hash),
    record_json {json} NOT NULL,
    received_at {time} NOT NULL,
    state_database TEXT,
    state_schema TEXT,
    node_type TEXT,
    node_name TEXT,
    target_database TEXT,
    target_schema TEXT,
    target_name TEXT,
    scan_id {uuid},
    record_hash TEXT
);
CREATE INDEX {prefix}warehouse_fingerprints_scope ON {prefix}warehouse_fingerprints (location_id, target, observed_at, event_id);
CREATE TABLE {prefix}development_locations (
    project_path TEXT NOT NULL,
    target TEXT NOT NULL,
    location_id {uuid} NOT NULL UNIQUE REFERENCES {prefix}locations(location_id),
    PRIMARY KEY (project_path, target)
);
CREATE INDEX {prefix}fingerprints_namespace ON {prefix}warehouse_fingerprints (location_id,target,state_database,state_schema,observed_at,event_id);
CREATE INDEX {prefix}freshness_namespace ON {prefix}warehouse_freshness (location_id,target,state_database,state_schema,observed_at,event_id);
CREATE TABLE {prefix}warehouse_audit_results (
    event_id {uuid} PRIMARY KEY,
    location_id {uuid} NOT NULL REFERENCES {prefix}locations(location_id),
    target TEXT NOT NULL,
    observed_at {time} NOT NULL,
    state_database TEXT,
    state_schema TEXT NOT NULL,
    audit_name TEXT NOT NULL,
    outcome TEXT NOT NULL,
    record_json {json} NOT NULL,
    received_at {time} NOT NULL,
    scan_id {uuid},
    binding_key TEXT,
    ignored BOOLEAN NOT NULL DEFAULT FALSE,
    record_hash TEXT
);
CREATE INDEX {prefix}audit_results_namespace ON {prefix}warehouse_audit_results (location_id,target,state_database,state_schema,observed_at,event_id);
CREATE INDEX {prefix}audit_results_binding ON {prefix}warehouse_audit_results (location_id,target,binding_key,observed_at,event_id);
CREATE TABLE {prefix}warehouse_janitor_events (
    event_id {uuid} PRIMARY KEY,
    location_id {uuid} NOT NULL REFERENCES {prefix}locations(location_id),
    target TEXT NOT NULL,
    observed_at {time} NOT NULL,
    state_database TEXT,
    state_schema TEXT NOT NULL,
    event_type TEXT NOT NULL,
    record_json {json} NOT NULL,
    received_at {time} NOT NULL,
    scan_id {uuid},
    record_hash TEXT
);
CREATE INDEX {prefix}janitor_events_namespace ON {prefix}warehouse_janitor_events (location_id,target,state_database,state_schema,observed_at,event_id);
CREATE TABLE {prefix}warehouse_migrations (
    event_id {uuid} PRIMARY KEY,
    location_id {uuid} NOT NULL REFERENCES {prefix}locations(location_id),
    target TEXT NOT NULL,
    observed_at {time} NOT NULL,
    state_database TEXT,
    state_schema TEXT NOT NULL,
    target_name TEXT,
    destination_model TEXT NOT NULL,
    decision TEXT NOT NULL,
    record_json {json} NOT NULL,
    received_at {time} NOT NULL,
    scan_id {uuid},
    record_hash TEXT
);
CREATE INDEX {prefix}migrations_namespace ON {prefix}warehouse_migrations (location_id,target,state_database,state_schema,observed_at,event_id);
CREATE INDEX {prefix}migrations_destination ON {prefix}warehouse_migrations (location_id,target,destination_model,observed_at,event_id);
CREATE TABLE {prefix}warehouse_old_name_views (
    event_id {uuid} PRIMARY KEY,
    location_id {uuid} NOT NULL REFERENCES {prefix}locations(location_id),
    target TEXT NOT NULL,
    observed_at {time} NOT NULL,
    state_database TEXT,
    state_schema TEXT NOT NULL,
    target_name TEXT,
    migration_event_id TEXT NOT NULL,
    event_type TEXT NOT NULL,
    record_json {json} NOT NULL,
    received_at {time} NOT NULL,
    scan_id {uuid},
    record_hash TEXT
);
CREATE INDEX {prefix}old_name_views_namespace ON {prefix}warehouse_old_name_views (location_id,target,state_database,state_schema,observed_at,event_id);
CREATE INDEX {prefix}old_name_views_migration ON {prefix}warehouse_old_name_views (location_id,target,migration_event_id,observed_at,event_id);
CREATE TABLE {prefix}warehouse_microbatches (
    event_id {uuid} PRIMARY KEY,
    location_id {uuid} NOT NULL REFERENCES {prefix}locations(location_id),
    target TEXT NOT NULL,
    observed_at {time} NOT NULL,
    state_database TEXT,
    state_schema TEXT NOT NULL,
    model_name TEXT NOT NULL,
    target_name TEXT NOT NULL,
    scope_kind TEXT NOT NULL,
    scope_key TEXT NOT NULL,
    record_type TEXT NOT NULL,
    execution_run_id TEXT NOT NULL,
    record_json {json} NOT NULL,
    received_at {time} NOT NULL,
    scan_id {uuid},
    record_hash TEXT
);
CREATE INDEX {prefix}microbatches_namespace ON {prefix}warehouse_microbatches (location_id,target,state_database,state_schema,observed_at,event_id);
CREATE INDEX {prefix}microbatches_model ON {prefix}warehouse_microbatches (location_id,target,model_name);
CREATE TABLE {prefix}warehouse_column_migrations (
    event_id {uuid} PRIMARY KEY,
    location_id {uuid} NOT NULL REFERENCES {prefix}locations(location_id),
    target TEXT NOT NULL,
    observed_at {time} NOT NULL,
    state_database TEXT,
    state_schema TEXT NOT NULL,
    record_json {json} NOT NULL,
    received_at {time} NOT NULL,
    scan_id {uuid},
    record_hash TEXT
);
CREATE INDEX {prefix}column_migrations_namespace ON {prefix}warehouse_column_migrations (location_id,target,state_database,state_schema,observed_at,event_id);
CREATE TABLE {prefix}warehouse_node_results (
    event_id {uuid} PRIMARY KEY,
    location_id {uuid} NOT NULL REFERENCES {prefix}locations(location_id),
    target TEXT NOT NULL,
    observed_at {time} NOT NULL,
    state_database TEXT,
    state_schema TEXT NOT NULL,
    record_json {json} NOT NULL,
    received_at {time} NOT NULL,
    scan_id {uuid},
    record_hash TEXT
);
CREATE INDEX {prefix}node_results_namespace ON {prefix}warehouse_node_results (location_id,target,state_database,state_schema,observed_at,event_id);
CREATE TABLE {prefix}warehouse_consumption (
    event_id {uuid} PRIMARY KEY,
    location_id {uuid} NOT NULL REFERENCES {prefix}locations(location_id),
    target TEXT NOT NULL,
    observed_at {time} NOT NULL,
    state_database TEXT,
    state_schema TEXT NOT NULL,
    record_json {json} NOT NULL,
    received_at {time} NOT NULL,
    scan_id {uuid},
    record_hash TEXT
);
CREATE INDEX {prefix}consumption_namespace ON {prefix}warehouse_consumption (location_id,target,state_database,state_schema,observed_at,event_id);
CREATE TABLE {prefix}warehouse_observations (
    event_id {uuid} PRIMARY KEY,
    location_id {uuid} NOT NULL REFERENCES {prefix}locations(location_id),
    target TEXT NOT NULL,
    observed_at {time} NOT NULL,
    state_database TEXT,
    state_schema TEXT NOT NULL,
    kind TEXT NOT NULL,
    node TEXT NOT NULL,
    record_json {json} NOT NULL,
    received_at {time} NOT NULL,
    scan_id {uuid},
    record_hash TEXT
);
CREATE INDEX {prefix}observations_namespace ON {prefix}warehouse_observations (location_id,target,state_database,state_schema,observed_at,event_id);
CREATE INDEX {prefix}observations_latest ON {prefix}warehouse_observations (location_id,target,kind,node,observed_at,event_id);
CREATE TABLE {prefix}warehouse_resource_costs (
    event_id {uuid} PRIMARY KEY,
    location_id {uuid} NOT NULL REFERENCES {prefix}locations(location_id),
    target TEXT NOT NULL,
    observed_at {time} NOT NULL,
    state_database TEXT,
    state_schema TEXT NOT NULL,
    run_id TEXT NOT NULL,
    orchestration_run_id TEXT,
    attempt BIGINT NOT NULL,
    resource_type TEXT NOT NULL,
    resource_name TEXT NOT NULL,
    run_started_at {time} NOT NULL,
    record_json {json} NOT NULL,
    received_at {time} NOT NULL,
    scan_id {uuid},
    record_hash TEXT
);
CREATE INDEX {prefix}resource_costs_namespace ON {prefix}warehouse_resource_costs (location_id,target,state_database,state_schema,observed_at,event_id);
CREATE INDEX {prefix}resource_costs_run ON {prefix}warehouse_resource_costs (location_id,target,run_id,attempt);
CREATE INDEX {prefix}resource_costs_orchestration_run ON {prefix}warehouse_resource_costs (orchestration_run_id);
CREATE INDEX {prefix}resource_costs_started ON {prefix}warehouse_resource_costs (location_id,target,run_started_at);
CREATE INDEX {prefix}freshness_source_latest ON {prefix}warehouse_freshness (
    location_id, target, (record_json ->> 'source_name'),
    (record_json ->> 'target_database'), (record_json ->> 'target_schema'),
    (record_json ->> 'target_name'), observed_at DESC, event_id DESC
);
CREATE INDEX {prefix}freshness_source_received ON {prefix}warehouse_freshness (
    location_id, target, (record_json ->> 'source_name'),
    (record_json ->> 'target_database'), (record_json ->> 'target_schema'),
    (record_json ->> 'target_name'), received_at DESC, observed_at DESC, event_id DESC
);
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
CREATE TABLE {prefix}warehouse_sync_completions (
    location_id {uuid} NOT NULL REFERENCES {prefix}locations(location_id),
    target TEXT NOT NULL,
    completed_at {time} NOT NULL,
    PRIMARY KEY (location_id, target)
);
CREATE TABLE {prefix}warehouse_catalog (
    event_id {uuid} PRIMARY KEY,
    location_id {uuid} NOT NULL REFERENCES {prefix}locations(location_id),
    target TEXT NOT NULL,
    state_database TEXT,
    state_schema TEXT NOT NULL,
    observed_at {time} NOT NULL,
    record_json {json} NOT NULL,
    received_at {time} NOT NULL,
    scan_id {uuid}
);
CREATE INDEX {prefix}warehouse_catalog_namespace ON {prefix}warehouse_catalog
    (location_id, target, state_schema, state_database, observed_at, event_id);
CREATE INDEX {prefix}fingerprint_node_latest ON {prefix}warehouse_fingerprints
    (location_id,target,node_type,node_name,target_database,target_schema,target_name,observed_at DESC,event_id DESC);
CREATE TABLE {prefix}warehouse_statistics (
    event_id {uuid} PRIMARY KEY,
    location_id {uuid} NOT NULL REFERENCES {prefix}locations(location_id),
    target TEXT NOT NULL,
    state_database TEXT,
    state_schema TEXT NOT NULL,
    relation_name TEXT NOT NULL,
    observed_at {time} NOT NULL,
    record_json {json} NOT NULL,
    received_at {time} NOT NULL
);
CREATE INDEX {prefix}statistics_relation_time ON {prefix}warehouse_statistics
    (location_id,target,state_schema,state_database,relation_name,observed_at,event_id);
CREATE INDEX {prefix}statistics_expiration ON {prefix}warehouse_statistics (observed_at,event_id);
CREATE INDEX {prefix}catalog_statistics_scan ON {prefix}warehouse_catalog
    (location_id,target,state_schema,state_database,event_id);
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
