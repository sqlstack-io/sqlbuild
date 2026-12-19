-- SQLBuild checks its source and document kinds when it publishes and reads a snapshot, so the core schema lists none.
ALTER TABLE {prefix}snapshot_sources DROP CONSTRAINT {prefix}snapshot_sources_kind_check;

ALTER TABLE {prefix}snapshot_documents DROP CONSTRAINT {prefix}snapshot_documents_kind_check;
