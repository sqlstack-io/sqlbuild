CREATE INDEX IF NOT EXISTS recall_events_invocation_statements ON recall_events(invocation_id, storage_id, statement_id, event_type) WHERE statement_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS recall_events_invocation_resources ON recall_events(invocation_id, resource_id, resource_name, resource_kind) WHERE resource_name IS NOT NULL;
CREATE INDEX IF NOT EXISTS recall_events_delivered_decisions ON recall_events(invocation_id) WHERE event_type IN ('run_nodes_held_back','run_node_waits','run_node_waits_cleared','run_worker_lost');
CREATE INDEX IF NOT EXISTS recall_events_platform ON recall_events(occurred_at) WHERE producer='platform';
CREATE INDEX IF NOT EXISTS recall_events_location_health ON recall_events((payload->'report'->'health'->>'kind'), occurred_at) WHERE event_type='location_health';
