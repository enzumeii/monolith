CREATE TABLE transfer_checkouts (
    id UUID PRIMARY KEY,
    guest_secret_hash BYTEA NOT NULL CHECK (octet_length(guest_secret_hash) = 32),
    owner_expires_at TIMESTAMPTZ NOT NULL,
    request_fingerprint BYTEA NOT NULL CHECK (octet_length(request_fingerprint) = 32),
    line_fingerprint BYTEA NOT NULL CHECK (octet_length(line_fingerprint) = 32),
    draft_number TEXT,
    CHECK (draft_number IS NULL OR length(draft_number) > 0)
);
