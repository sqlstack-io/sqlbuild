-- A clone or janitor run records what it did to each relation, view or function beside the node's
-- outcome. Build rows leave it empty, so a node's last build is a row without an action.
ALTER TABLE {prefix}run_nodes ADD COLUMN action TEXT;
