-- The invocations view names the group run a server worker's invocation belongs to. The upgrade creates
-- the view again from this release's definition after the last migration.
DROP VIEW IF EXISTS invocations;
