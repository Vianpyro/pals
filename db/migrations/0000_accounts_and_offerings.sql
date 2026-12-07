-- An account is not an identity: another provider is a new value, never a migration (ADR-0049)

CREATE TYPE identity_provider AS ENUM ('ets-ldap');

CREATE TABLE accounts (
    id uuid PRIMARY KEY
);

CREATE TABLE identities (
    provider identity_provider NOT NULL,
    subject text NOT NULL CHECK (subject <> ''),
    account uuid NOT NULL REFERENCES accounts ON DELETE CASCADE,

    PRIMARY KEY (provider, subject),
    -- The directory ignores case: one spelling per person
    CONSTRAINT identities_ldap_lowercase CHECK (provider <> 'ets-ldap' OR subject = lower(subject))
);

-- A course given in one term: everything a term holds is keyed by its offering (ADR-0012)

CREATE DOMAIN identifier AS text CHECK (value ~ '^[a-z0-9-]+$');

CREATE TABLE offerings (
    id identifier PRIMARY KEY,
    course identifier NOT NULL, -- names the content directory courses/<course>
    term identifier NOT NULL,

    UNIQUE (course, term)
);
