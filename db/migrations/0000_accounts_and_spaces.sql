-- An account is not an identity, so another provider is a new value, never a migration (ADR-0049)

CREATE TYPE theme_preference AS ENUM ('system', 'light', 'dark');

CREATE TABLE accounts (
    id uuid PRIMARY KEY,
    theme theme_preference NOT NULL DEFAULT 'system'
);

CREATE DOMAIN identifier AS text CHECK (value ~ '^[a-z0-9-]+$');

-- The host names its providers; a slug stays pinned to what it designates (ADR-0057)

CREATE TYPE identity_protocol AS ENUM ('ldap', 'oidc');

CREATE TABLE identity_providers (
    slug identifier PRIMARY KEY,
    protocol identity_protocol NOT NULL,
    anchor text NOT NULL CHECK (anchor <> ''),
    retired_at timestamptz,

    UNIQUE (slug, protocol),
    UNIQUE (protocol, anchor)
);

CREATE TABLE identities (
    provider identifier NOT NULL,
    protocol identity_protocol NOT NULL,
    -- 255 bytes is the most an OpenID provider may send as its sub claim
    subject text NOT NULL CHECK (subject <> '' AND octet_length(subject) <= 255),
    account uuid NOT NULL REFERENCES accounts ON DELETE CASCADE,
    -- The profile as the provider last sent it, refreshed at each sign-in
    name text,
    email text CHECK (email = lower(email)),

    PRIMARY KEY (provider, subject),
    FOREIGN KEY (provider, protocol) REFERENCES identity_providers (slug, protocol),
    -- The directory ignores case, so one spelling per person
    CONSTRAINT identities_ldap_lowercase CHECK (protocol <> 'ldap' OR subject = lower(subject))
);

-- What everything belongs to. For now, a course given in one term (ADR-0049)

CREATE TABLE spaces (
    id identifier PRIMARY KEY,
    course identifier NOT NULL, -- names the content directory courses/<course>
    term identifier NOT NULL,
    title text NOT NULL CHECK (title <> '' AND title = btrim(title) AND title !~ '[[:cntrl:]]'),
    owner uuid NOT NULL REFERENCES accounts,

    UNIQUE (course, term)
);
