-- Optional, user-initiated copies are independent of the short-lived session rows.
CREATE TABLE IF NOT EXISTS libraries (
    account text PRIMARY KEY CHECK (account ~ '^[0-9a-f]{32}$'),
    snapshot bytea NOT NULL CHECK (octet_length(snapshot) <= 65536),
    expires_at timestamptz NOT NULL
);
CREATE INDEX IF NOT EXISTS libraries_expiry ON libraries (expires_at);
