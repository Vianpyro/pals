-- An account is not an identity: another provider is a new value, never a migration (ADR-0049)

CREATE TYPE identity_provider AS ENUM ('ets-ldap');

CREATE TYPE theme_preference AS ENUM ('system', 'light', 'dark');

CREATE TABLE accounts (
    id uuid PRIMARY KEY,
    theme theme_preference NOT NULL DEFAULT 'system'
);

CREATE TABLE identities (
    provider identity_provider NOT NULL,
    subject text NOT NULL CHECK (subject <> ''),
    account uuid NOT NULL REFERENCES accounts ON DELETE CASCADE,

    PRIMARY KEY (provider, subject),
    -- The directory ignores case: one spelling per person
    CONSTRAINT identities_ldap_lowercase CHECK (provider <> 'ets-ldap' OR subject = lower(subject))
);

-- What everything belongs to: for now, a course given in one term (ADR-0049)

CREATE DOMAIN identifier AS text CHECK (value ~ '^[a-z0-9-]+$');

CREATE TABLE spaces (
    id identifier PRIMARY KEY,
    course identifier NOT NULL, -- names the content directory courses/<course>
    term identifier NOT NULL,
    owner uuid NOT NULL REFERENCES accounts,

    UNIQUE (course, term)
);
