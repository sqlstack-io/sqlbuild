-- Existing nodes keep their own source links. New nodes may share another key's links in the same snapshot.
ALTER TABLE sqb_snapshot_nodes ADD COLUMN source_owner TEXT;
ALTER TABLE sqb_snapshot_sources RENAME TO sqb_source_links;
ALTER TABLE sqb_source_links RENAME CONSTRAINT sqb_snapshot_sources_pkey TO sqb_source_links_pkey;
ALTER TABLE sqb_source_links RENAME CONSTRAINT sqb_snapshot_sources_kind_check TO sqb_source_links_kind_check;
ALTER TABLE sqb_source_links RENAME CONSTRAINT sqb_snapshot_sources_text_hash_fkey TO sqb_source_links_text_hash_fkey;
ALTER TABLE sqb_source_links RENAME CONSTRAINT sqb_snapshot_sources_snapshot_id_node_key_fkey TO sqb_source_links_snapshot_id_node_key_fkey;
CREATE VIEW sqb_snapshot_sources AS
SELECT n.snapshot_id, n.node_key, s.kind, s.text_hash
FROM sqb_snapshot_nodes n JOIN sqb_source_links s
ON s.snapshot_id=n.snapshot_id AND s.node_key=COALESCE(n.source_owner, n.node_key);
