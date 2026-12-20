-- When the location last reported progress on a claimed plan or republish, and the step it was on.
-- Work stored before this, and work whose location never reports progress, has neither.
ALTER TABLE {prefix}location_work ADD COLUMN last_progress_at {time};

ALTER TABLE {prefix}location_work ADD COLUMN progress_step TEXT;

CREATE INDEX IF NOT EXISTS {prefix}location_work_open ON {prefix}location_work(expires_at) WHERE completed_at IS NULL;

-- When the store's writer lock was last let go after a hold longer than a location's progress ping
-- interval. Pings waited for it, so stalls are undecided until their limit has passed since.
CREATE TABLE {prefix}writer_holds (
    singleton BIGINT PRIMARY KEY CHECK (singleton = 1),
    ended_at {time} NOT NULL
);
