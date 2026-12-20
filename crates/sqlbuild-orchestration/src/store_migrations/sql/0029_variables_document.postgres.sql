-- Snapshots carry the project's variables for their target in a new 'variables' document: values,
-- declarations, the target's values and the nodes that read each. The Plan page lists them after --vars.
ALTER TABLE {prefix}snapshot_documents DROP CONSTRAINT {prefix}snapshot_documents_kind_check;

ALTER TABLE {prefix}snapshot_documents ADD CONSTRAINT {prefix}snapshot_documents_kind_check CHECK (kind IN ('jobs', 'groups', 'triggers', 'roles', 'lineage', 'columns', 'providers', 'connection', 'discovered', 'discovered_assets', 'janitor', 'variables'));
