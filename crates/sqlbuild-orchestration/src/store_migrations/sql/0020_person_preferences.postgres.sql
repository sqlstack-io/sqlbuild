-- Each person's UI preferences, one row per allowed key. A person reads and writes only their own.
CREATE TABLE {prefix}person_preferences (
    principal_id {uuid} NOT NULL REFERENCES {prefix}principals(principal_id),
    preference_key TEXT NOT NULL,
    value TEXT NOT NULL,
    PRIMARY KEY (principal_id, preference_key)
);
