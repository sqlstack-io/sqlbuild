-- When each location target last completed a full warehouse history sync, as the server received its report. It
-- outlasts the window of recent health reports people read. Existing targets start without one.
CREATE TABLE {prefix}warehouse_sync_completions (
    location_id {uuid} NOT NULL REFERENCES {prefix}locations(location_id),
    target TEXT NOT NULL,
    completed_at {time} NOT NULL,
    PRIMARY KEY (location_id, target)
);
