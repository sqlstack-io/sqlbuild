-- How many warnings a node's finishing fact reported. Their text stays in the fact itself, which needs
-- view.evidence to read. Rows stored before this count none.
ALTER TABLE {prefix}run_nodes ADD COLUMN warning_count BIGINT NOT NULL DEFAULT 0;
