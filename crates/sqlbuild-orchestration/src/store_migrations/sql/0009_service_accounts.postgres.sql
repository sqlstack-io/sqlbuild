-- Service accounts: principals that call with API keys instead of signing in. A key is stored only
-- as its SHA-256, and its prefix identifies it in lists and the audit log.
CREATE TABLE {prefix}service_accounts (
    principal_id {uuid} PRIMARY KEY REFERENCES {prefix}principals(principal_id),
    description TEXT,
    created_by TEXT NOT NULL
);
CREATE TABLE {prefix}service_account_keys (
    key_id {uuid} PRIMARY KEY,
    principal_id {uuid} NOT NULL REFERENCES {prefix}principals(principal_id),
    secret_hash TEXT NOT NULL UNIQUE,
    prefix TEXT NOT NULL,
    origin TEXT NOT NULL CHECK (origin IN ('issued', 'imported')),
    created_at {time} NOT NULL,
    created_by TEXT NOT NULL,
    expires_at {time},
    revoked_at {time},
    last_used_at {time}
);
CREATE INDEX {prefix}service_account_keys_principal ON {prefix}service_account_keys(principal_id);
