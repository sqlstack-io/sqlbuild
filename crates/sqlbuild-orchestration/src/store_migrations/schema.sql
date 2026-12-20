CREATE TABLE {prefix}installation (
    singleton BIGINT PRIMARY KEY CHECK (singleton = 1),
    installation_id {uuid} NOT NULL,
    created_at {time} NOT NULL
);
CREATE TABLE {prefix}locations (
    location_id {uuid} PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    created_by TEXT NOT NULL,
    created_at {time} NOT NULL,
    archived_at {time}
);
CREATE TABLE {prefix}source_texts (
    text_hash TEXT PRIMARY KEY,
    body {binary} NOT NULL
);
CREATE TABLE {prefix}node_definitions (
    node_hash TEXT PRIMARY KEY,
    body {binary} NOT NULL
);
CREATE TABLE {prefix}documents (
    document_hash TEXT PRIMARY KEY,
    body {binary} NOT NULL
);
CREATE TABLE {prefix}snapshots (
    snapshot_id {uuid} PRIMARY KEY,
    location_id {uuid} NOT NULL REFERENCES {prefix}locations(location_id),
    target TEXT NOT NULL,
    generation BIGINT NOT NULL CHECK (generation > 0),
    git_revision TEXT,
    git_dirty BOOLEAN NOT NULL,
    git_author TEXT,
    image_id TEXT,
    environment_hash TEXT NOT NULL,
    {prefix}version TEXT NOT NULL,
    manifest_digest TEXT NOT NULL,
    published_at {time} NOT NULL,
    UNIQUE (location_id, target, generation),
    UNIQUE (location_id, target, snapshot_id)
);
CREATE INDEX {prefix}snapshots_location_time ON {prefix}snapshots(location_id, target, published_at);
CREATE TABLE {prefix}snapshot_nodes (
    snapshot_id {uuid} NOT NULL REFERENCES {prefix}snapshots(snapshot_id),
    node_key TEXT NOT NULL,
    node_kind TEXT NOT NULL,
    node_hash TEXT NOT NULL REFERENCES {prefix}node_definitions(node_hash),
    source_owner TEXT,
    PRIMARY KEY (snapshot_id, node_key)
);
CREATE TABLE {prefix}source_links (
    snapshot_id {uuid} NOT NULL,
    node_key TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('raw_sql', 'compiled_sql', 'python_source')),
    text_hash TEXT NOT NULL REFERENCES {prefix}source_texts(text_hash),
    PRIMARY KEY (snapshot_id, node_key, kind),
    FOREIGN KEY (snapshot_id, node_key) REFERENCES {prefix}snapshot_nodes(snapshot_id, node_key)
);
CREATE VIEW {prefix}snapshot_sources AS
SELECT n.snapshot_id, n.node_key, s.kind, s.text_hash
FROM {prefix}snapshot_nodes n JOIN {prefix}source_links s
ON s.snapshot_id=n.snapshot_id AND s.node_key=COALESCE(n.source_owner, n.node_key);
CREATE TABLE {prefix}snapshot_documents (
    snapshot_id {uuid} NOT NULL REFERENCES {prefix}snapshots(snapshot_id),
    kind TEXT NOT NULL CHECK (kind IN ('jobs', 'groups', 'triggers', 'roles', 'lineage', 'columns', 'providers', 'connection', 'discovered', 'discovered_assets', 'janitor', 'variables', 'declarations')),
    document_hash TEXT NOT NULL REFERENCES {prefix}documents(document_hash),
    PRIMARY KEY (snapshot_id, kind)
);
CREATE TABLE {prefix}current_snapshots (
    location_id {uuid} NOT NULL,
    target TEXT NOT NULL,
    snapshot_id {uuid} NOT NULL,
    PRIMARY KEY (location_id, target),
    FOREIGN KEY (location_id, target, snapshot_id)
        REFERENCES {prefix}snapshots(location_id, target, snapshot_id)
);
CREATE TABLE {prefix}changed_builds (
    location_id {uuid} NOT NULL REFERENCES {prefix}locations(location_id),
    target TEXT NOT NULL,
    generation BIGINT NOT NULL,
    reported_at {time} NOT NULL,
    report_json {json} NOT NULL,
    PRIMARY KEY (location_id, target)
);
CREATE TABLE {prefix}snapshot_changes (
    snapshot_id {uuid} NOT NULL REFERENCES {prefix}snapshots(snapshot_id),
    change_seq BIGINT NOT NULL,
    change_kind TEXT NOT NULL CHECK (change_kind IN ('added', 'changed', 'removed')),
    subject_key TEXT NOT NULL,
    before_hash TEXT,
    after_hash TEXT,
    PRIMARY KEY (snapshot_id, change_seq)
);
CREATE TABLE {prefix}scheduler_lease (
    name TEXT PRIMARY KEY CHECK (name = 'scheduler'),
    holder {uuid} NOT NULL,
    epoch BIGINT NOT NULL CHECK (epoch > 0),
    expires_at {time} NOT NULL
);
CREATE TABLE {prefix}jobs (
    location_id {uuid} NOT NULL REFERENCES {prefix}locations(location_id),
    target TEXT NOT NULL,
    job_key TEXT NOT NULL,
    snapshot_id {uuid} NOT NULL REFERENCES {prefix}snapshots(snapshot_id),
    kind TEXT NOT NULL CHECK (kind IN ('job', 'group')),
    definition_json {json} NOT NULL,
    PRIMARY KEY (location_id, target, job_key)
);
CREATE TABLE {prefix}triggers (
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
CREATE TABLE {prefix}trigger_state (
    trigger_id {uuid} PRIMARY KEY REFERENCES {prefix}triggers(trigger_id),
    status TEXT NOT NULL CHECK (status IN ('running', 'paused')),
    status_override TEXT CHECK (status_override IN ('running', 'paused')),
    started_at {time} NOT NULL,
    cursor_json {json},
    last_tick_for {time},
    next_due_at {time}
);
CREATE INDEX {prefix}trigger_state_due ON {prefix}trigger_state(next_due_at) WHERE status = 'running';
CREATE TABLE {prefix}ticks (
    tick_id {uuid} PRIMARY KEY,
    trigger_id {uuid} NOT NULL REFERENCES {prefix}triggers(trigger_id),
    scheduled_for {time} NOT NULL,
    evaluated_at {time} NOT NULL,
    epoch BIGINT NOT NULL,
    outcome TEXT NOT NULL CHECK (outcome IN ('requested', 'covered', 'skipped')),
    run_id {uuid},
    covered_by_run_id {uuid},
    active_run_id {uuid},
    missed_count BIGINT,
    first_missed_at {time},
    last_missed_at {time},
    UNIQUE (trigger_id, scheduled_for)
);
CREATE INDEX {prefix}ticks_trigger_time ON {prefix}ticks(trigger_id, scheduled_for);
CREATE TABLE {prefix}runs (
    run_id {uuid} PRIMARY KEY,
    location_id {uuid} NOT NULL REFERENCES {prefix}locations(location_id),
    target TEXT NOT NULL,
    snapshot_id {uuid} NOT NULL REFERENCES {prefix}snapshots(snapshot_id),
    image_id TEXT,
    kind TEXT NOT NULL CHECK (kind IN ('job', 'group', 'adhoc')),
    origin TEXT NOT NULL CHECK (origin IN ('manual', 'schedule', 'sensor', 'rerun', 'backfill')),
    job_key TEXT,
    parent_run_id {uuid} REFERENCES {prefix}runs(run_id),
    root_run_id {uuid} NOT NULL,
    trigger_id {uuid} REFERENCES {prefix}triggers(trigger_id),
    tick_id {uuid} REFERENCES {prefix}ticks(tick_id),
    rerun_of_run_id {uuid} REFERENCES {prefix}runs(run_id),
    requested_by TEXT NOT NULL,
    priority BIGINT NOT NULL DEFAULT 0,
    selection_json {json} NOT NULL,
    request_json {json} NOT NULL,
    authored_json {json},
    write_set_digest TEXT NOT NULL,
    rewrite_history BOOLEAN NOT NULL DEFAULT FALSE,
    status TEXT NOT NULL CHECK (status IN ('queued', 'launched', 'running', 'unresponsive', 'success', 'warn', 'failed', 'cancelled', 'skipped', 'blocked')),
    status_reason TEXT,
    queued_at {time} NOT NULL,
    launched_at {time},
    started_at {time},
    ended_at {time},
    cancel_requested_at {time},
    node_counts_json {json} NOT NULL,
    ignored_audit_failures BIGINT NOT NULL DEFAULT 0,
    last_event_storage_id BIGINT NOT NULL,
    worker_instance {uuid},
    container_id TEXT,
    claimed_at {time},
    last_heartbeat_at {time},
    node_set_storage_id BIGINT
);
CREATE INDEX {prefix}runs_location_time ON {prefix}runs(location_id, target, queued_at);
CREATE INDEX {prefix}runs_location_ended ON {prefix}runs(location_id, target, ended_at);
CREATE INDEX {prefix}runs_queue ON {prefix}runs(priority DESC, queued_at) WHERE status = 'queued';
CREATE INDEX {prefix}runs_active ON {prefix}runs(location_id, target, job_key) WHERE status IN ('queued', 'launched', 'running', 'unresponsive');
CREATE TABLE {prefix}run_nodes (
    run_id {uuid} NOT NULL REFERENCES {prefix}runs(run_id),
    node_key TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('pending', 'running', 'success', 'warn', 'failed', 'skipped', 'cancelled', 'not_run')),
    writes BOOLEAN NOT NULL,
    started_at {time},
    ended_at {time},
    rows_affected BIGINT,
    error_code TEXT,
    skipped_because_of TEXT,
    kind TEXT NOT NULL DEFAULT 'node' CHECK (kind IN ('node', 'check')),
    finished_storage_id BIGINT,
    table_rows BIGINT,
    rows_so_far BIGINT,
    no_change_reason TEXT,
    materialization TEXT,
    action TEXT,
    changed_storage_id BIGINT,
    warning_count BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (run_id, node_key)
);
CREATE INDEX {prefix}run_nodes_node ON {prefix}run_nodes(node_key, run_id);
CREATE INDEX {prefix}run_nodes_finished ON {prefix}run_nodes(finished_storage_id)
WHERE finished_storage_id IS NOT NULL;
CREATE INDEX {prefix}run_nodes_decisive ON {prefix}run_nodes(node_key, finished_storage_id)
WHERE finished_storage_id IS NOT NULL AND status IN ('success', 'failed');
CREATE INDEX {prefix}run_nodes_changed ON {prefix}run_nodes(run_id, changed_storage_id)
WHERE changed_storage_id IS NOT NULL;
CREATE TABLE {prefix}run_output (
    run_id {uuid} PRIMARY KEY REFERENCES {prefix}runs(run_id),
    next_chunk BIGINT NOT NULL,
    line_count BIGINT NOT NULL,
    head_bytes BIGINT NOT NULL,
    tail_bytes BIGINT NOT NULL,
    stored_bytes BIGINT NOT NULL,
    omitted_bytes BIGINT NOT NULL,
    omitted_lines BIGINT NOT NULL,
    dropped_bytes BIGINT NOT NULL
);
CREATE TABLE {prefix}run_output_chunks (
    run_id {uuid} NOT NULL REFERENCES {prefix}run_output(run_id),
    chunk BIGINT NOT NULL,
    claim_id {uuid} NOT NULL,
    batch BIGINT NOT NULL,
    object_key TEXT NOT NULL,
    text_bytes BIGINT NOT NULL,
    received_at {time} NOT NULL,
    part TEXT NOT NULL CHECK (part IN ('head', 'tail')),
    PRIMARY KEY (run_id, chunk),
    UNIQUE (run_id, claim_id, batch)
);
CREATE TABLE {prefix}run_output_segments (
    run_id {uuid} NOT NULL,
    chunk BIGINT NOT NULL,
    node_key TEXT NOT NULL,
    stream TEXT NOT NULL CHECK (stream IN ('stdout', 'stderr')),
    run_line BIGINT NOT NULL,
    node_line BIGINT NOT NULL,
    line_count BIGINT NOT NULL,
    text_offset BIGINT NOT NULL,
    text_bytes BIGINT NOT NULL,
    read_at {time},
    PRIMARY KEY (run_id, run_line),
    FOREIGN KEY (run_id, chunk) REFERENCES {prefix}run_output_chunks(run_id, chunk)
);
CREATE INDEX {prefix}run_output_segments_node ON {prefix}run_output_segments(run_id, node_key, node_line);
CREATE INDEX {prefix}run_output_segments_chunk ON {prefix}run_output_segments(run_id, chunk);
CREATE TABLE {prefix}run_output_streams (
    run_id {uuid} NOT NULL REFERENCES {prefix}run_output(run_id),
    node_key TEXT NOT NULL,
    stream TEXT NOT NULL CHECK (stream IN ('stdout', 'stderr')),
    line_count BIGINT NOT NULL,
    text_bytes BIGINT NOT NULL,
    mark_count BIGINT NOT NULL,
    PRIMARY KEY (run_id, node_key, stream)
);
CREATE TABLE {prefix}run_output_marks (
    run_id {uuid} NOT NULL REFERENCES {prefix}run_output(run_id),
    node_key TEXT NOT NULL,
    node_line BIGINT NOT NULL,
    stream TEXT NOT NULL CHECK (stream IN ('stdout', 'stderr')),
    level TEXT NOT NULL CHECK (level IN ('error', 'warning')),
    text TEXT NOT NULL,
    PRIMARY KEY (run_id, node_key, node_line)
);
CREATE TABLE {prefix}run_node_logs (
    run_id {uuid} NOT NULL REFERENCES {prefix}runs(run_id),
    event_id {uuid} NOT NULL,
    node_key TEXT NOT NULL,
    level TEXT NOT NULL CHECK (level IN ('info', 'warning', 'error')),
    message TEXT NOT NULL,
    logged_at {time} NOT NULL,
    PRIMARY KEY (run_id, event_id)
);
CREATE TABLE {prefix}write_claims (
    target TEXT NOT NULL,
    node_key TEXT NOT NULL,
    run_id {uuid} NOT NULL REFERENCES {prefix}runs(run_id),
    PRIMARY KEY (target, node_key)
);
CREATE INDEX {prefix}write_claims_run ON {prefix}write_claims(run_id);
CREATE TABLE {prefix}write_claim_waits (
    target TEXT NOT NULL,
    node_key TEXT NOT NULL,
    run_id {uuid} NOT NULL REFERENCES {prefix}runs(run_id),
    claimed_storage_id BIGINT NOT NULL,
    PRIMARY KEY (target, node_key, run_id)
);
CREATE INDEX {prefix}write_claim_waits_run ON {prefix}write_claim_waits(run_id);
CREATE TABLE {prefix}concurrency_slots (
    group_key TEXT NOT NULL,
    slot BIGINT NOT NULL CHECK (slot > 0),
    run_id {uuid} NOT NULL REFERENCES {prefix}runs(run_id),
    PRIMARY KEY (group_key, slot)
);
CREATE INDEX {prefix}concurrency_slots_run ON {prefix}concurrency_slots(run_id);
CREATE TABLE {prefix}principals (
    principal_id {uuid} PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    created_at {time} NOT NULL,
    disabled_at {time}
);
CREATE TABLE {prefix}access_tokens (
    token_id {uuid} PRIMARY KEY,
    secret_hash TEXT NOT NULL,
    location_id {uuid} REFERENCES {prefix}locations(location_id),
    run_id {uuid} REFERENCES {prefix}runs(run_id),
    scope_json {json} NOT NULL,
    created_at {time} NOT NULL,
    expires_at {time} NOT NULL,
    revoked_at {time},
    CHECK (
        (location_id IS NOT NULL AND run_id IS NULL)
        OR (location_id IS NULL AND run_id IS NOT NULL)
    )
);
CREATE INDEX {prefix}access_tokens_location ON {prefix}access_tokens(location_id);
CREATE INDEX {prefix}access_tokens_run ON {prefix}access_tokens(run_id);
CREATE TABLE {prefix}security_audit (
    event_id {uuid} PRIMARY KEY,
    occurred_at {time} NOT NULL,
    actor TEXT NOT NULL,
    action TEXT NOT NULL,
    granting_role TEXT NOT NULL,
    request_id {uuid} NOT NULL,
    ip_address TEXT,
    scope_json {json} NOT NULL,
    before_json {json} NOT NULL,
    after_json {json} NOT NULL,
    storage_id BIGINT
);
CREATE INDEX {prefix}security_audit_time ON {prefix}security_audit(occurred_at, event_id);
CREATE INDEX {prefix}security_audit_trigger ON {prefix}security_audit((scope_json ->> 'trigger_id'), occurred_at, event_id)
WHERE action = 'trigger.changed';
CREATE TABLE {prefix}location_instances (
    instance_id {uuid} PRIMARY KEY,
    location_id {uuid} NOT NULL REFERENCES {prefix}locations(location_id),
    target TEXT NOT NULL,
    last_seen_at {time} NOT NULL,
    health_json {json} NOT NULL,
    last_silence_at {time},
    target_silent_before {time}
);
CREATE INDEX {prefix}location_instances_location_seen ON {prefix}location_instances(location_id, last_seen_at);
CREATE TABLE {prefix}location_work (
    request_id {uuid} PRIMARY KEY,
    location_id {uuid} NOT NULL REFERENCES {prefix}locations(location_id),
    target TEXT NOT NULL,
    snapshot_id {uuid} NOT NULL REFERENCES {prefix}snapshots(snapshot_id),
    generation BIGINT NOT NULL,
    request_json {json} NOT NULL,
    requested_by TEXT NOT NULL,
    requested_at {time} NOT NULL,
    expires_at {time} NOT NULL,
    claim_id {uuid},
    session_id {uuid} REFERENCES {prefix}location_instances(instance_id),
    claimed_until {time},
    result_json {json},
    completed_at {time},
    last_progress_at {time},
    progress_step TEXT,
    last_polled_at {time},
    left_at {time},
    claimed_at {time}
);
CREATE INDEX {prefix}location_work_pending ON {prefix}location_work(location_id, target, requested_at);
CREATE TABLE {prefix}writer_holds (
    singleton BIGINT PRIMARY KEY CHECK (singleton = 1),
    ended_at {time} NOT NULL
);
CREATE TABLE {prefix}plan_diffs (
    request_id {uuid} NOT NULL REFERENCES {prefix}location_work(request_id),
    model TEXT NOT NULL,
    diff_json {json} NOT NULL,
    PRIMARY KEY (request_id, model)
);
CREATE TABLE {prefix}platform_sink_deliveries (
    sink_id TEXT NOT NULL,
    storage_id BIGINT NOT NULL,
    event_id TEXT NOT NULL,
    delivered_at {time} NOT NULL,
    PRIMARY KEY (sink_id, storage_id)
);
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
CREATE TABLE {prefix}sensor_deliveries (
    trigger_id {uuid} NOT NULL REFERENCES {prefix}triggers(trigger_id),
    event_id TEXT NOT NULL,
    PRIMARY KEY (trigger_id, event_id)
);
CREATE TABLE {prefix}run_requests (
    trigger_id {uuid} NOT NULL REFERENCES {prefix}triggers(trigger_id),
    job_key TEXT NOT NULL,
    run_key TEXT NOT NULL,
    evaluation_id {uuid} NOT NULL,
    run_id {uuid} NOT NULL REFERENCES {prefix}runs(run_id),
    PRIMARY KEY (trigger_id, job_key, run_key)
);
CREATE INDEX {prefix}runs_terminal_cursor ON {prefix}runs(location_id, target, job_key, last_event_storage_id)
WHERE status IN ('success', 'warn', 'failed', 'cancelled', 'skipped', 'blocked');
CREATE INDEX {prefix}runs_parent ON {prefix}runs(parent_run_id) WHERE parent_run_id IS NOT NULL;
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
CREATE TABLE {prefix}password_credentials (
    principal_id {uuid} PRIMARY KEY REFERENCES {prefix}principals(principal_id),
    credential_id {uuid} NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    changed_at {time} NOT NULL
);
CREATE TABLE {prefix}sessions (
    session_id {uuid} PRIMARY KEY,
    principal_id {uuid} NOT NULL REFERENCES {prefix}principals(principal_id),
    credential_id {uuid},
    secret_hash TEXT NOT NULL,
    csrf_hash TEXT NOT NULL,
    created_at {time} NOT NULL,
    expires_at {time} NOT NULL,
    revoked_at {time}
);
CREATE INDEX {prefix}sessions_person ON {prefix}sessions(principal_id);
CREATE TABLE {prefix}service_accounts (
    principal_id {uuid} PRIMARY KEY REFERENCES {prefix}principals(principal_id),
    description TEXT,
    created_by TEXT NOT NULL
);
CREATE TABLE {prefix}service_account_keys (
    key_id {uuid} PRIMARY KEY,
    principal_id {uuid} NOT NULL REFERENCES {prefix}principals(principal_id),
    secret_hash TEXT NOT NULL UNIQUE,
    prefix TEXT NOT NULL,
    origin TEXT NOT NULL CHECK (origin IN ('issued', 'imported')),
    created_at {time} NOT NULL,
    created_by TEXT NOT NULL,
    expires_at {time},
    revoked_at {time},
    last_used_at {time}
);
CREATE INDEX {prefix}service_account_keys_principal ON {prefix}service_account_keys(principal_id);
CREATE TABLE {prefix}password_login_attempts (
    attempt_id {uuid} PRIMARY KEY,
    identity_key TEXT NOT NULL,
    peer_address TEXT NOT NULL,
    attempted_at {time} NOT NULL
);
CREATE INDEX {prefix}password_login_user_time ON {prefix}password_login_attempts(identity_key, attempted_at);
CREATE INDEX {prefix}password_login_peer_time ON {prefix}password_login_attempts(peer_address, attempted_at);
CREATE INDEX {prefix}password_login_time ON {prefix}password_login_attempts(attempted_at);
CREATE TABLE {prefix}oidc_login_flows (
    flow_id {uuid} PRIMARY KEY,
    configuration_id TEXT NOT NULL,
    state_hash TEXT NOT NULL UNIQUE,
    browser_hash TEXT NOT NULL,
    nonce TEXT NOT NULL,
    pkce_verifier TEXT NOT NULL,
    expires_at {time} NOT NULL
);
CREATE INDEX {prefix}oidc_login_flows_expiry ON {prefix}oidc_login_flows(expires_at);
CREATE TABLE {prefix}role_assignments (
    assignment_id {uuid} PRIMARY KEY,
    principal_id {uuid} NOT NULL REFERENCES {prefix}principals(principal_id),
    role_key TEXT NOT NULL,
    location_id {uuid} REFERENCES {prefix}locations(location_id),
    target TEXT,
    active_key TEXT NOT NULL UNIQUE
);
CREATE INDEX {prefix}role_assignments_principal ON {prefix}role_assignments(principal_id);
CREATE TABLE {prefix}person_groups (
    principal_id {uuid} NOT NULL REFERENCES {prefix}principals(principal_id),
    group_name TEXT NOT NULL,
    PRIMARY KEY (principal_id, group_name)
);
CREATE TABLE {prefix}person_preferences (
    principal_id {uuid} NOT NULL REFERENCES {prefix}principals(principal_id),
    preference_key TEXT NOT NULL,
    value TEXT NOT NULL,
    PRIMARY KEY (principal_id, preference_key)
);
CREATE TABLE {prefix}group_roles (
    group_name TEXT NOT NULL,
    role_key TEXT NOT NULL,
    location_id {uuid},
    target TEXT
);
CREATE INDEX {prefix}fingerprints_namespace ON {prefix}warehouse_fingerprints (location_id,target,state_database,state_schema,observed_at,event_id);
CREATE INDEX {prefix}freshness_namespace ON {prefix}warehouse_freshness (location_id,target,state_database,state_schema,observed_at,event_id);
CREATE UNIQUE INDEX {prefix}security_audit_storage_id ON {prefix}security_audit(storage_id);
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
CREATE TABLE {prefix}security_audit_deliveries (
    sink_id TEXT NOT NULL,
    storage_id BIGINT NOT NULL,
    event_id TEXT NOT NULL,
    delivered_at {time} NOT NULL,
    PRIMARY KEY (sink_id, storage_id)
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
CREATE TABLE {prefix}cli_login_flows (
    flow_id {uuid} PRIMARY KEY,
    client_hash TEXT NOT NULL,
    browser_hash TEXT NOT NULL,
    expires_at {time} NOT NULL,
    principal_id {uuid},
    session_id {uuid}
);
CREATE INDEX {prefix}cli_login_expiry ON {prefix}cli_login_flows(expires_at);
CREATE INDEX IF NOT EXISTS {prefix}runs_tick ON {prefix}runs(tick_id);
CREATE INDEX IF NOT EXISTS {prefix}ticks_expiry ON {prefix}ticks(scheduled_for) WHERE outcome = 'covered';
CREATE INDEX IF NOT EXISTS {prefix}runs_snapshot ON {prefix}runs(snapshot_id);
CREATE INDEX IF NOT EXISTS {prefix}snapshot_nodes_hash ON {prefix}snapshot_nodes(node_hash);
CREATE INDEX IF NOT EXISTS {prefix}snapshot_sources_hash ON {prefix}source_links(text_hash);
CREATE INDEX IF NOT EXISTS {prefix}snapshot_documents_hash ON {prefix}snapshot_documents(document_hash);
CREATE TABLE {prefix}effective_roles (
    location_id {uuid} NOT NULL,
    target TEXT NOT NULL,
    role_key TEXT NOT NULL,
    resolved_grants_json TEXT NOT NULL,
    PRIMARY KEY (location_id, target, role_key)
);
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
