-- A claimed run waits for each node another run holds, in the order runs were claimed, and the
-- holder's release hands the node to the earliest waiter.
CREATE TABLE sqb_write_claim_waits (
    target TEXT NOT NULL,
    node_key TEXT NOT NULL,
    run_id {uuid} NOT NULL REFERENCES sqb_runs(run_id),
    claimed_storage_id BIGINT NOT NULL,
    PRIMARY KEY (target, node_key, run_id)
);
CREATE INDEX sqb_write_claim_waits_run ON sqb_write_claim_waits(run_id);
