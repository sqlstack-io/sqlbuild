-- Snapshots carry the project's janitor retention settings, after defaults, in a new 'janitor'
-- document. An ad-hoc janitor is checked against it before it runs.
ALTER TABLE sqb_snapshot_documents DROP CONSTRAINT sqb_snapshot_documents_kind_check;

ALTER TABLE sqb_snapshot_documents ADD CONSTRAINT sqb_snapshot_documents_kind_check CHECK (kind IN ('jobs', 'groups', 'triggers', 'roles', 'lineage', 'columns', 'providers', 'connection', 'discovered', 'discovered_assets', 'janitor'));
