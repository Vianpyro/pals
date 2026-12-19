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
    'all_groups' -- without it, a capability reaches only its holder's groups (ADR-0020)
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

-- A member holds one or more roles; their capabilities add up. The directory gives identity, never roles (ADR-0017)

CREATE TABLE member_roles (
    space identifier NOT NULL,
    account uuid NOT NULL REFERENCES accounts,
    role identifier NOT NULL,

    PRIMARY KEY (space, account, role),
    FOREIGN KEY (space, role) REFERENCES roles ON DELETE CASCADE
);

-- API: checks a capability in a space on every access
GRANT SELECT ON member_roles, role_capabilities TO api;
-- API: maps a space to its content directory
GRANT SELECT ON spaces TO api;
