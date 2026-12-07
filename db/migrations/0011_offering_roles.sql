-- Who holds which role in a space (ADR-0012)
-- The directory gives identity, never roles (ADR-0017); admin is global and lives elsewhere

CREATE TYPE offering_role AS ENUM (
    'student',
    'ta',
    'instructor',
    'coordinator'
);

CREATE TABLE offering_roles (
    space identifier NOT NULL REFERENCES spaces ON DELETE CASCADE,
    account uuid NOT NULL REFERENCES accounts,
    role offering_role NOT NULL,

    PRIMARY KEY (space, account)
);

GRANT SELECT ON offering_roles TO api;
-- API: maps a space to its content directory
GRANT SELECT ON spaces TO api;
