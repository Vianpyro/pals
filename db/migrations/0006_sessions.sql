-- Session opened by an LDAP sign-in (ADR-0017)
-- Only the token's hash is stored, so reading this table or a backup of it opens no session

CREATE TABLE sessions (
    token_hash bytea PRIMARY KEY CHECK (octet_length(token_hash) = 32),
    account uuid NOT NULL REFERENCES accounts ON DELETE CASCADE,
    opened_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL DEFAULT now() + interval '12 hours',

    CONSTRAINT sessions_expire_after_opening CHECK (expires_at > opened_at)
);

-- API: opens, checks and closes sessions
GRANT SELECT, INSERT, DELETE ON sessions TO api;

-- LDAP sign-ins that may count against the directory's lockout (ADR-0057)
CREATE TABLE sign_in_failures (
    id uuid PRIMARY KEY,
    identifier text NOT NULL CHECK (identifier <> '' AND octet_length(identifier) <= 255),
    address inet NOT NULL,
    at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX sign_in_failures_identifier ON sign_in_failures (identifier, at);

-- API: counts, takes and forgets attempts
GRANT SELECT, INSERT, DELETE ON sign_in_failures TO api;

-- OpenID sign-ins under way (ADR-0057). Each is single use and taken back by the state's hash before any call
-- to the provider, so a replayed callback finds nothing
CREATE TABLE sign_in_attempts (
    state_hash bytea PRIMARY KEY CHECK (octet_length(state_hash) = 32),
    provider identifier NOT NULL REFERENCES identity_providers,
    pkce_verifier text NOT NULL,
    nonce text NOT NULL,
    return_to text NOT NULL,
    expires_at timestamptz NOT NULL DEFAULT now() + interval '10 minutes'
);

-- API: starts, finishes and forgets attempts
GRANT SELECT, INSERT, DELETE ON sign_in_attempts TO api;
