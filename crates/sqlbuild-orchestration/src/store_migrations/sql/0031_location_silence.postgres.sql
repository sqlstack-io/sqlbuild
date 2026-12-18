-- A new heartbeat must not revive a claim that already stalled.
ALTER TABLE sqb_location_instances ADD COLUMN last_silence_at {time};
ALTER TABLE sqb_location_instances ADD COLUMN target_silent_before {time};

ALTER TABLE sqb_location_work ADD COLUMN claimed_at {time};
