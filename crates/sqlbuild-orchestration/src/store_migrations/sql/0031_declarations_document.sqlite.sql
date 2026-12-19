-- Snapshots carry the source of each job, group and trigger declaration in a new 'declarations'
-- document, which the job and trigger pages show as their code.
CREATE TABLE {prefix}snapshot_documents_v2 (
    snapshot_id {uuid} NOT NULL REFERENCES {prefix}snapshots(snapshot_id),
    kind TEXT NOT NULL CHECK (kind IN ('jobs', 'groups', 'triggers', 'roles', 'lineage', 'columns', 'providers', 'connection', 'discovered', 'discovered_assets', 'janitor', 'variables', 'declarations')),
    document_hash TEXT NOT NULL REFERENCES {prefix}documents(document_hash),
    PRIMARY KEY (snapshot_id, kind)
);

INSERT INTO {prefix}snapshot_documents_v2 (snapshot_id, kind, document_hash) SELECT snapshot_id, kind, document_hash FROM {prefix}snapshot_documents;

DROP TABLE {prefix}snapshot_documents;

ALTER TABLE {prefix}snapshot_documents_v2 RENAME TO {prefix}snapshot_documents;

CREATE INDEX IF NOT EXISTS {prefix}snapshot_documents_hash ON {prefix}snapshot_documents(document_hash);
