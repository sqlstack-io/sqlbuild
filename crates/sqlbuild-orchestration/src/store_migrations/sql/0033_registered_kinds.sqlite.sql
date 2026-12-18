-- SQLBuild checks its source and document kinds when it publishes and reads a snapshot, so the core schema lists none.
CREATE TABLE {prefix}snapshot_sources_v2 (
    snapshot_id {uuid} NOT NULL,
    node_key TEXT NOT NULL,
    kind TEXT NOT NULL,
    text_hash TEXT NOT NULL REFERENCES {prefix}source_texts(text_hash),
    PRIMARY KEY (snapshot_id, node_key, kind),
    FOREIGN KEY (snapshot_id, node_key) REFERENCES {prefix}snapshot_nodes(snapshot_id, node_key)
);

INSERT INTO {prefix}snapshot_sources_v2 (snapshot_id, node_key, kind, text_hash) SELECT snapshot_id, node_key, kind, text_hash FROM {prefix}snapshot_sources;

DROP TABLE {prefix}snapshot_sources;

ALTER TABLE {prefix}snapshot_sources_v2 RENAME TO {prefix}snapshot_sources;

CREATE INDEX IF NOT EXISTS {prefix}snapshot_sources_hash ON {prefix}snapshot_sources(text_hash);

CREATE TABLE {prefix}snapshot_documents_v2 (
    snapshot_id {uuid} NOT NULL REFERENCES {prefix}snapshots(snapshot_id),
    kind TEXT NOT NULL,
    document_hash TEXT NOT NULL REFERENCES {prefix}documents(document_hash),
    PRIMARY KEY (snapshot_id, kind)
);

INSERT INTO {prefix}snapshot_documents_v2 (snapshot_id, kind, document_hash) SELECT snapshot_id, kind, document_hash FROM {prefix}snapshot_documents;

DROP TABLE {prefix}snapshot_documents;

ALTER TABLE {prefix}snapshot_documents_v2 RENAME TO {prefix}snapshot_documents;

CREATE INDEX IF NOT EXISTS {prefix}snapshot_documents_hash ON {prefix}snapshot_documents(document_hash);
