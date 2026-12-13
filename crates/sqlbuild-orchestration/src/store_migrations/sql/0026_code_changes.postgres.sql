-- A deploy records a Python node whose only change is the code it imports as `code_changed`.
ALTER TABLE sqb_snapshot_changes DROP CONSTRAINT sqb_snapshot_changes_change_kind_check;

ALTER TABLE sqb_snapshot_changes ADD CONSTRAINT sqb_snapshot_changes_change_kind_check CHECK (change_kind IN ('added', 'changed', 'code_changed', 'removed'));
