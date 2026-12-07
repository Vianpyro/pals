-- Closed catalog of capabilities (ADR-0049)

CREATE TYPE capability AS ENUM (
    'run',
    'view_results',
    'view_private_content',
    'view_accommodations',
    'manage_accommodations',
    'manage_schedules',
    'manage_sources',
    'manage_members',
    'manage_roles',
    'rejudge',
    'all_groups' -- the other reach only the groups of their holder (ADR-0020)
);

CREATE TABLE roles (
    space identifier NOT NULL REFERENCES spaces ON DELETE CASCADE,
    name identifier NOT NULL,
    rank integer NOT NULL CHECK (rank > 0),

    PRIMARY KEY (space, name),
    UNIQUE (space, rank)
);

CREATE TABLE role_capabilities (
    space identifier NOT NULL,
    role identifier NOT NULL,
    capability capability NOT NULL,

    PRIMARY KEY (space, role, capability),
    FOREIGN KEY (space, role) REFERENCES roles ON DELETE CASCADE
);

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
