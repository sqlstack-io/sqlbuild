CREATE INDEX IF NOT EXISTS {prefix}warehouse_fingerprints_text ON {prefix}warehouse_fingerprints(definition_text_hash);
CREATE INDEX IF NOT EXISTS {prefix}warehouse_catalog_received ON {prefix}warehouse_catalog(location_id, target, received_at);
CREATE INDEX IF NOT EXISTS {prefix}warehouse_fingerprints_received ON {prefix}warehouse_fingerprints(location_id, target, received_at);
CREATE INDEX IF NOT EXISTS {prefix}warehouse_consumption_received ON {prefix}warehouse_consumption(location_id, target, received_at);
CREATE INDEX IF NOT EXISTS {prefix}warehouse_observations_received ON {prefix}warehouse_observations(location_id, target, received_at);
