-- Snapshots name the for_each assets reading each discovered set in a new 'discovered_assets'
-- document.
ALTER TABLE {prefix}snapshot_documents DROP CONSTRAINT {prefix}snapshot_documents_kind_check;

ALTER TABLE {prefix}snapshot_documents ADD CONSTRAINT {prefix}snapshot_documents_kind_check CHECK (kind IN ('jobs', 'groups', 'triggers', 'roles', 'lineage', 'columns', 'providers', 'connection', 'discovered', 'discovered_assets'));
