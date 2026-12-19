-- The judge has no direct access to jobs and claims them only through this function (ADR-0001)
-- Abandoned jobs are reclaimed first (ADR-0010)

CREATE FUNCTION claim_job()
RETURNS TABLE (
    id uuid,
    contract integer,
    kind job_kind,
    space identifier,
    course identifier,
    activity identifier,
    exercise identifier,
    release revision,
    author uuid,
    work jsonb,
    enqueued_at timestamptz
)
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp
BEGIN ATOMIC
    UPDATE public.jobs SET state = 'failed', finished_at = now()
    WHERE jobs.state = 'running' AND jobs.renewed_at < now() - interval '2 minutes' AND jobs.claims >= 3;

    -- A reclaimed job reports its build and cases again (ADR-0030)
    DELETE FROM public.job_builds USING public.jobs
    WHERE job_builds.job = jobs.id AND jobs.state = 'running' AND jobs.renewed_at < now() - interval '2 minutes';

    DELETE FROM public.job_cases USING public.jobs
    WHERE job_cases.job = jobs.id AND jobs.state = 'running' AND jobs.renewed_at < now() - interval '2 minutes';

    UPDATE public.jobs SET state = 'waiting', claimed_at = NULL, renewed_at = NULL
    WHERE jobs.state = 'running' AND jobs.renewed_at < now() - interval '2 minutes';

    UPDATE public.jobs SET state = 'running', claimed_at = now(), renewed_at = now(), claims = jobs.claims + 1
    FROM public.spaces
    WHERE spaces.id = jobs.space AND jobs.id = (
        SELECT j.id FROM public.jobs j
        WHERE j.state = 'waiting'
        ORDER BY j.enqueued_at, j.id LIMIT 1 FOR UPDATE SKIP LOCKED
    )
    RETURNING jobs.id, jobs.contract, jobs.kind, jobs.space, spaces.course, jobs.activity, jobs.exercise, jobs.release, jobs.author, jobs.work, jobs.enqueued_at;
END;

REVOKE EXECUTE ON FUNCTION claim_job() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION claim_job() TO judge;

-- A job outlives its two minutes only while its judge renews it
CREATE FUNCTION renew_job(job uuid)
RETURNS boolean
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp
BEGIN ATOMIC
    WITH renewed AS (
        UPDATE public.jobs
        SET renewed_at = now()
        WHERE jobs.id = job AND jobs.state = 'running'
        RETURNING 1
    )
    SELECT count(*) = 1 FROM renewed;
END;

REVOKE EXECUTE ON FUNCTION renew_job(uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION renew_job(uuid) TO judge;
