-- The release a graded sitting opened on, which its draw, access, tests and grade read (ADR-0044)

CREATE TABLE sittings (
    space identifier NOT NULL REFERENCES spaces ON DELETE CASCADE,
    activity identifier NOT NULL,
    group_id identifier,
    account uuid REFERENCES accounts ON DELETE CASCADE,
    release revision NOT NULL,
    opened_at timestamptz NOT NULL DEFAULT now(),

    CONSTRAINT sittings_key UNIQUE NULLS NOT DISTINCT (space, activity, group_id, account),
    CONSTRAINT sittings_one_owner CHECK (num_nonnulls(group_id, account) <= 1),
    FOREIGN KEY (space, group_id) REFERENCES groups ON DELETE CASCADE
);

GRANT SELECT, INSERT ON sittings TO api;
GRANT SELECT ON sittings TO judge;
