-- When the person who asked for a plan last read it, and when they said they left its page. A plan no one has
-- read for a while, or left a short while ago, is cancelled. Plans stored before this count from when they were asked.
ALTER TABLE {prefix}location_work ADD COLUMN last_polled_at {time};

ALTER TABLE {prefix}location_work ADD COLUMN left_at {time};
