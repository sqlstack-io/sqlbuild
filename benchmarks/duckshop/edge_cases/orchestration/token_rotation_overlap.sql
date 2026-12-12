-- A token replaced with an overlap works until its scheduled revocation, can't be rotated again, and can still be revoked at once.
INSERT INTO sqb_locations (location_id, name, created_by, created_at)
VALUES ('00000000-0000-4000-8000-000000000041', 'overlapping-orders', 'synthetic-operator', '2020-01-01T00:00:00Z');
INSERT INTO sqb_access_tokens
    (token_id, secret_hash, location_id, scope_json, created_at, expires_at, revoked_at)
VALUES (
    '00000000-0000-4000-8000-000000000042',
    '0000000000000000000000000000000000000000000000000000000000000000',
    '00000000-0000-4000-8000-000000000041',
    '{"kind":"location","location_id":"00000000-0000-4000-8000-000000000041"}',
    '2020-01-01T00:00:00Z',
    '2999-01-01T00:00:00Z',
    '2998-01-01T00:00:00Z'
);
