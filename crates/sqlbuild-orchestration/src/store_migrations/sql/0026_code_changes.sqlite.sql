-- A deploy records a Python node whose only change is the code it imports as `code_changed`.
CREATE TABLE sqb_snapshot_changes_v2 (
    snapshot_id {uuid} NOT NULL REFERENCES sqb_snapshots(snapshot_id),
    change_seq BIGINT NOT NULL,
    change_kind TEXT NOT NULL CHECK (change_kind IN ('added', 'changed', 'code_changed', 'removed')),
    subject_key TEXT NOT NULL,
    before_hash TEXT,
    after_hash TEXT,
    PRIMARY KEY (snapshot_id, change_seq)
);

INSERT INTO sqb_snapshot_changes_v2 (snapshot_id, change_seq, change_kind, subject_key, before_hash, after_hash) SELECT snapshot_id, change_seq, change_kind, subject_key, before_hash, after_hash FROM sqb_snapshot_changes;

DROP TABLE sqb_snapshot_changes;

ALTER TABLE sqb_snapshot_changes_v2 RENAME TO sqb_snapshot_changes;
