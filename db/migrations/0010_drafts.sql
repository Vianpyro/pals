-- The server copy of each student's draft of an exercise (ADR-0038)

CREATE TABLE drafts (
    author uuid NOT NULL REFERENCES accounts ON DELETE CASCADE,
    space identifier NOT NULL REFERENCES spaces ON DELETE CASCADE,
    activity identifier NOT NULL,
    exercise identifier NOT NULL,
    revision bigint NOT NULL CHECK (revision > 0),
    work jsonb NOT NULL CHECK (jsonb_typeof(work) = 'object'), -- contracts::Work (ADR-0041)
    saved_at timestamptz NOT NULL DEFAULT now(),

    PRIMARY KEY (author, space, activity, exercise)
);

GRANT SELECT, INSERT, UPDATE (revision, work, saved_at) ON drafts TO api;
