-- Snapshots carry the source of each job, group and trigger declaration in a new 'declarations'
-- document, which the job and trigger pages show as their code.
ALTER TABLE sqb_snapshot_documents DROP CONSTRAINT sqb_snapshot_documents_kind_check;

ALTER TABLE sqb_snapshot_documents ADD CONSTRAINT sqb_snapshot_documents_kind_check CHECK (kind IN ('jobs', 'groups', 'triggers', 'roles', 'lineage', 'columns', 'providers', 'connection', 'discovered', 'discovered_assets', 'janitor', 'variables', 'declarations'));
