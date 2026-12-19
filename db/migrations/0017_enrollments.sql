-- Enrollment by an email the provider vouches for, before the person's first sign-in (ADR-0057)

CREATE TABLE pending_enrollments (
    space identifier NOT NULL REFERENCES spaces ON DELETE CASCADE,
    provider identifier NOT NULL REFERENCES identity_providers,
    email text NOT NULL CHECK (email <> '' AND email = lower(email)),
    role identifier NOT NULL,

    PRIMARY KEY (space, provider, email),
    FOREIGN KEY (space, role) REFERENCES roles ON DELETE CASCADE
);

-- A sign-in looks up its own email across every space
CREATE INDEX ON pending_enrollments (provider, email);

-- A resolved email line. The next roster finds its person through it even after their email changed.
-- No role, because member_roles holds it. No cascade from accounts, so an account still bound is not deleted.
CREATE TABLE email_bindings (
    space identifier NOT NULL REFERENCES spaces ON DELETE CASCADE,
    provider identifier NOT NULL REFERENCES identity_providers,
    email text NOT NULL CHECK (email <> '' AND email = lower(email)),
    account uuid NOT NULL REFERENCES accounts,

    PRIMARY KEY (space, provider, email),
    UNIQUE (space, account)
);

-- API: resolves a person's pending enrollments when they sign in
GRANT SELECT, DELETE ON pending_enrollments TO api;
GRANT INSERT ON email_bindings, member_roles TO api;
