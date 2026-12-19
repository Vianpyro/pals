-- When an activity opens is entered in the platform, never in the content (ADR-0020)

-- A subgroup splits a group for labs; only a group can be a parent, so subgroups never nest (ADR-0044)
CREATE TABLE groups (
    space identifier NOT NULL REFERENCES spaces ON DELETE CASCADE,
    id identifier NOT NULL,
    parent identifier NULL,
    depth smallint GENERATED ALWAYS AS (CASE WHEN parent IS NULL THEN 0 ELSE 1 END) STORED,
    parent_depth smallint GENERATED ALWAYS AS (CASE WHEN parent IS NOT NULL THEN 0 END) STORED,

    PRIMARY KEY (space, id),
    UNIQUE (space, id, depth),
    FOREIGN KEY (space, parent, parent_depth) REFERENCES groups (space, id, depth) ON DELETE CASCADE
);

-- A student is in one group per space, their subgroup when they have one
CREATE TABLE group_members (
    space identifier NOT NULL,
    account uuid NOT NULL REFERENCES accounts ON DELETE CASCADE,
    group_id identifier NOT NULL,

    PRIMARY KEY (space, account),
    FOREIGN KEY (space, group_id) REFERENCES groups ON DELETE CASCADE
);

CREATE TABLE schedules (
    space identifier NOT NULL REFERENCES spaces ON DELETE CASCADE,
    activity identifier NOT NULL,
    group_id identifier NULL,
    account uuid NULL REFERENCES accounts ON DELETE CASCADE,
    opens_at timestamptz NOT NULL,
    closes_at timestamptz NULL,

    UNIQUE NULLS NOT DISTINCT (space, activity, group_id, account),
    FOREIGN KEY (space, group_id) REFERENCES groups ON DELETE CASCADE,
    CONSTRAINT schedules_group_or_account CHECK (group_id IS NULL OR account IS NULL),
    CONSTRAINT schedules_closes_after_opening CHECK (closes_at > opens_at)
);

-- How far a schedule row reaches
CREATE TYPE schedule_scope AS ENUM ('extension', 'subgroup', 'group', 'space');

-- The rows that apply to one student: their extension, their subgroup's, their group's and the space's
CREATE FUNCTION schedule_windows(space text, activity text, account uuid)
RETURNS TABLE (scope schedule_scope, group_id text, opens_at timestamptz, closes_at timestamptz)
LANGUAGE sql STABLE
BEGIN ATOMIC
    SELECT
        CASE
            WHEN s.account IS NOT NULL THEN 'extension'
            WHEN s.group_id IS NULL THEN 'space'
            WHEN g.parent IS NULL THEN 'group'
            ELSE 'subgroup'
        END::public.schedule_scope,
        s.group_id::text, s.opens_at, s.closes_at
    FROM public.schedules s
    LEFT JOIN public.groups g ON g.space = s.space AND g.id = s.group_id
    WHERE s.space = schedule_windows.space AND s.activity = schedule_windows.activity
        AND (
            s.account = schedule_windows.account
            OR s.group_id IN (
                SELECT reached.id
                FROM public.group_members m
                JOIN public.groups own ON own.space = m.space AND own.id = m.group_id
                CROSS JOIN LATERAL (VALUES (own.id), (own.parent)) AS reached (id)
                WHERE m.space = schedule_windows.space AND m.account = schedule_windows.account
            )
            OR (s.group_id IS NULL AND s.account IS NULL)
        );
END;

-- API and Judge: read the schedule on every access to an activity
GRANT SELECT ON groups, group_members, schedules TO api, judge;
REVOKE EXECUTE ON FUNCTION schedule_windows(text, text, uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION schedule_windows(text, text, uuid) TO api, judge;
