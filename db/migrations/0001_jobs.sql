-- Submission queue (ADR-0001)

CREATE TYPE job_state as ENUM (
    'waiting',
    'running',
    'done',
    'replaced',
    'failed'
);

CREATE TYPE job_kind AS ENUM (
    'precheck',
    'check',
    'final'
);

CREATE TYPE case_verdict AS ENUM (
    'passed',
    'wrong-answer',
    'wrong-format',
    'failed',
    'crashed',
    'timed-out',
    'not-run'
);

CREATE TYPE build_outcome AS ENUM (
    'built',
    'failed',
    'timed-out'
);

CREATE DOMAIN revision AS text CHECK (value ~ '^[0-9a-f]+$');

CREATE TABLE jobs (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    contract integer NOT NULL CHECK (contract > 0),
    kind job_kind NOT NULL DEFAULT 'check',
    space identifier NOT NULL REFERENCES spaces ON DELETE CASCADE,
    activity identifier NOT NULL, -- (ADR-0043)
    exercise identifier NOT NULL,
    release revision NOT NULL,
    author uuid NOT NULL REFERENCES accounts ON DELETE CASCADE,
    work jsonb NOT NULL CHECK (jsonb_typeof(work) = 'object'), -- contracts::Work (ADR-0041)
    state job_state NOT NULL DEFAULT 'waiting',
    enqueued_at timestamptz NOT NULL DEFAULT now(),
    claimed_at timestamptz,
    renewed_at timestamptz, -- The judge still works on it (ADR-0001)
    claims integer NOT NULL DEFAULT 0 CHECK (claims >= 0),
    finished_at timestamptz,
    result jsonb,

    CONSTRAINT jobs_precheck_is_code CHECK (kind <> 'precheck' OR work->>'type' = 'code'),
    CONSTRAINT jobs_claimed_when_run CHECK ((claimed_at IS NOT NULL) = (state IN ('running', 'done', 'failed'))),
    CONSTRAINT jobs_finished_when_over CHECK ((finished_at IS NOT NULL) = (state IN ('done', 'replaced', 'failed'))),
    CONSTRAINT jobs_result_when_done CHECK ((result IS NOT NULL) = (state = 'done')),
    CONSTRAINT jobs_claimed_after_enqueued CHECK (claimed_at >= enqueued_at),
    CONSTRAINT jobs_renewed_once_claimed CHECK ((renewed_at IS NULL) = (claimed_at IS NULL) AND renewed_at >= claimed_at),
    CONSTRAINT jobs_finished_after_start CHECK (finished_at >= coalesce(claimed_at, enqueued_at))
);

CREATE TABLE job_cases (
    job uuid NOT NULL REFERENCES jobs ON DELETE CASCADE,
    position integer NOT NULL CHECK (position >= 0),
    verdict case_verdict NOT NULL CHECK (verdict <> 'not-run'),
    -- A program's output (ADR-0045)
    actual text CHECK (octet_length(actual) <= 64 * 1024), -- (ADR-0042)
    truncated boolean,
    name text CHECK (name ~ '^[A-Za-z_][A-Za-z0-9_]*$'),
    message text CHECK (octet_length(message) <= 64 * 1024),

    PRIMARY KEY (job, position),
    CONSTRAINT job_cases_output_or_test CHECK (num_nonnulls(actual, name) = 1 AND (actual IS NULL) = (truncated IS NULL)),
    CONSTRAINT job_cases_verdict_of_kind CHECK (CASE WHEN name IS NULL THEN verdict <> 'failed' ELSE verdict NOT IN ('wrong-answer', 'wrong-format') END),
    CONSTRAINT job_cases_message_when_failed CHECK ((message IS NOT NULL) = (verdict = 'failed'))
);

-- A job's compilation, reported before its first case; a pack without one reports none (ADR-0030)
CREATE TABLE job_builds (
    job uuid PRIMARY KEY REFERENCES jobs ON DELETE CASCADE,
    outcome build_outcome NOT NULL,
    diagnostics text CHECK (octet_length(diagnostics) <= 64 * 1024), -- (ADR-0042)
    truncated boolean,

    CONSTRAINT job_builds_diagnostics_unless_timed_out CHECK ((diagnostics IS NULL) = (outcome = 'timed-out') AND (diagnostics IS NULL) = (truncated IS NULL))
);

CREATE INDEX jobs_waiting_idx ON jobs (enqueued_at, id) WHERE state = 'waiting';
CREATE INDEX jobs_running_idx ON jobs (renewed_at) WHERE state = 'running';
