-- The Recall delivery listing reads one delivered scheduler decision per run instead of every event the run recorded.
CREATE INDEX IF NOT EXISTS recall_events_delivered_decisions ON recall_events(invocation_id) WHERE event_type IN ('run_nodes_held_back','run_node_waits','run_node_waits_cleared','run_worker_lost');
