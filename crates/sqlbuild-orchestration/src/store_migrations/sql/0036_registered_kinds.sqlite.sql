-- SQLBuild checks its source and document kinds when it publishes and reads a snapshot, so the core schema lists none.
DROP VIEW {prefix}snapshot_sources;

CREATE TABLE {prefix}source_links_v2 (
    snapshot_id {uuid} NOT NULL,
    node_key TEXT NOT NULL,
    kind TEXT NOT NULL,
    text_hash TEXT NOT NULL REFERENCES {prefix}source_texts(text_hash),
    PRIMARY KEY (snapshot_id, node_key, kind),
    FOREIGN KEY (snapshot_id, node_key) REFERENCES {prefix}snapshot_nodes(snapshot_id, node_key)
);

INSERT INTO {prefix}source_links_v2 (snapshot_id, node_key, kind, text_hash) SELECT snapshot_id, node_key, kind, text_hash FROM {prefix}source_links;

DROP TABLE {prefix}source_links;

ALTER TABLE {prefix}source_links_v2 RENAME TO {prefix}source_links;

CREATE INDEX IF NOT EXISTS {prefix}snapshot_sources_hash ON {prefix}source_links(text_hash);

CREATE VIEW {prefix}snapshot_sources AS
SELECT n.snapshot_id, n.node_key, s.kind, s.text_hash
FROM {prefix}snapshot_nodes n JOIN {prefix}source_links s
ON s.snapshot_id=n.snapshot_id AND s.node_key=COALESCE(n.source_owner, n.node_key);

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
