-- The single schema version hands over to per-component versions, and each component records itself after this.
DELETE FROM {prefix}schema_components;
