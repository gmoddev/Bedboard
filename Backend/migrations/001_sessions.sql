-- Account bans survive expiry. Ordinary account rows are removed after the last session.
CREATE TABLE IF NOT EXISTS accounts (
    uuid text PRIMARY KEY CHECK (uuid ~ '^[0-9a-f]{32}$'),
    blocked boolean NOT NULL DEFAULT false
);

CREATE TABLE IF NOT EXISTS sessions (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    account text NOT NULL UNIQUE REFERENCES accounts(uuid),
    expires_at timestamptz NOT NULL,
    ticket_hash bytea UNIQUE,
    ticket_until timestamptz NOT NULL
);
CREATE INDEX IF NOT EXISTS sessions_expiry ON sessions (expires_at);

CREATE TABLE IF NOT EXISTS grants (
    digest bytea PRIMARY KEY CHECK (octet_length(digest) = 32),
    session_id bigint NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    client text NOT NULL CHECK (client IN ('Desktop', 'Link')),
    kind text NOT NULL CHECK (kind IN ('access', 'refresh')),
    expires_at timestamptz NOT NULL,
    used boolean NOT NULL DEFAULT false
);
CREATE INDEX IF NOT EXISTS grants_by_session ON grants (session_id);
CREATE UNIQUE INDEX IF NOT EXISTS current_grant ON grants (session_id, client, kind) WHERE NOT used;
