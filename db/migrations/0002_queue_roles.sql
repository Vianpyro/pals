-- Least privilege on the queue (ADR-0001, ADR-0004)
-- Login users and their passwords come from Ansible, which runs GRANT judge TO <user>.

DO $$
BEGIN
    CREATE ROLE api NOLOGIN;
EXCEPTION WHEN duplicate_object OR unique_violation THEN
    RAISE NOTICE 'Role api already exists, skipping creation.';
END $$;

DO $$
BEGIN
    CREATE ROLE judge NOLOGIN;
EXCEPTION WHEN duplicate_object OR unique_violation THEN
    RAISE NOTICE 'Role judge already exists, skipping creation.';
END $$;

DO $$
BEGIN
    CREATE ROLE metrics NOLOGIN;
EXCEPTION WHEN duplicate_object OR unique_violation THEN
    RAISE NOTICE 'Role metrics already exists, skipping creation.';
END $$;

-- Dashboards: the queue's states and timings, never its code or its authors (ADR-0019)
GRANT SELECT (id, kind, space, state, enqueued_at, claimed_at, renewed_at, claims, finished_at) ON jobs TO metrics;

-- API: enqueues, reads results, replaces a waiting run (ADR-0030)
GRANT SELECT, INSERT, UPDATE (state, finished_at) ON jobs TO api;

-- API: finds the account of a person who signs in, or creates it
GRANT SELECT, INSERT ON accounts, identities TO api;
GRANT SELECT, INSERT, UPDATE (retired_at) ON identity_providers TO api;
GRANT UPDATE (name, email) ON identities TO api;
