-- A run as its author sees it in their history, with whether every case passed (ADR-0030)
-- Per-case detail of visible tests is read elsewhere; hidden ones never show which case failed

CREATE VIEW runs AS
SELECT id, author, space, activity, exercise, kind, state, enqueued_at, COALESCE((result -> 'cases') <@ '["passed"]', result -> 'score' = '100') AS passed
FROM jobs
WHERE kind <> 'final';

GRANT SELECT ON runs TO api;
GRANT SELECT ON job_cases TO api;
GRANT SELECT ON job_builds TO api;
