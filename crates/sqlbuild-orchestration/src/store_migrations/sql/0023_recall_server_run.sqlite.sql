-- The invocations view names the group run a server worker's invocation belongs to. The migration's step
-- creates the view again from this release's definition.
DROP VIEW IF EXISTS invocations;
