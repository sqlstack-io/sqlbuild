-- A run's nodes say what each one did: the rows a rebuilt table holds, rows written so far while
-- it runs, and why a node that ran changed nothing. A node the run never reached is `not_run`,
-- apart from a node something upstream skipped. Each node also keeps the materialization its
-- snapshot gave it, so listing a run's nodes reads no snapshot.
CREATE TABLE {prefix}run_nodes_v2 (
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
    PRIMARY KEY (run_id, node_key)
);

INSERT INTO {prefix}run_nodes_v2 (run_id, node_key, status, writes, started_at, ended_at, rows_affected, error_code, skipped_because_of, kind, finished_storage_id) SELECT run_id, node_key, status, writes, started_at, ended_at, rows_affected, error_code, skipped_because_of, kind, finished_storage_id FROM {prefix}run_nodes;

DROP TABLE {prefix}run_nodes;

ALTER TABLE {prefix}run_nodes_v2 RENAME TO {prefix}run_nodes;

CREATE INDEX {prefix}run_nodes_node ON {prefix}run_nodes(node_key, run_id);

CREATE INDEX {prefix}run_nodes_finished ON {prefix}run_nodes(finished_storage_id) WHERE finished_storage_id IS NOT NULL;

CREATE INDEX {prefix}run_nodes_decisive ON {prefix}run_nodes(node_key, finished_storage_id) WHERE finished_storage_id IS NOT NULL AND status IN ('success', 'failed');
