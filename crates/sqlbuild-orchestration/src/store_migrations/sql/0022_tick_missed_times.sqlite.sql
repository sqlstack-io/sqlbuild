-- What a catch-up tick folded in after a gap with no scheduler: how many due times it covers, its own included,
-- and the first and last of those before its own. They are written with the tick. On-time ticks, and ticks
-- stored before this, have none.
ALTER TABLE {prefix}ticks ADD COLUMN missed_count BIGINT;

ALTER TABLE {prefix}ticks ADD COLUMN first_missed_at {time};

ALTER TABLE {prefix}ticks ADD COLUMN last_missed_at {time};
