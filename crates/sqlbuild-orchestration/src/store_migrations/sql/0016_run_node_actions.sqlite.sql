-- A clone or janitor run records what it did to each relation, view or function beside the node's
-- outcome; build rows leave it empty, so a node's last build is a row without an action.
ALTER TABLE sqb_run_nodes ADD COLUMN action TEXT;
