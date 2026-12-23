CREATE INDEX IF NOT EXISTS {prefix}warehouse_fingerprints_text ON {prefix}warehouse_fingerprints(definition_text_hash);
CREATE INDEX IF NOT EXISTS {prefix}warehouse_catalog_received ON {prefix}warehouse_catalog(location_id, target, received_at);
CREATE INDEX IF NOT EXISTS {prefix}warehouse_fingerprints_received ON {prefix}warehouse_fingerprints(location_id, target, received_at);
CREATE INDEX IF NOT EXISTS {prefix}warehouse_consumption_received ON {prefix}warehouse_consumption(location_id, target, received_at);
CREATE INDEX IF NOT EXISTS {prefix}warehouse_observations_received ON {prefix}warehouse_observations(location_id, target, received_at);
CREATE INDEX IF NOT EXISTS recall_events_invocation_statements ON recall_events(invocation_id, storage_id, statement_id, event_type) WHERE statement_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS recall_events_invocation_resources ON recall_events(invocation_id, resource_id, resource_name, resource_kind) WHERE resource_name IS NOT NULL;
CREATE INDEX IF NOT EXISTS recall_events_delivered_decisions ON recall_events(invocation_id) WHERE event_type IN ('run_nodes_held_back','run_node_waits','run_node_waits_cleared','run_worker_lost');
