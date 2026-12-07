-- At the close, each saved draft becomes the student's final submission (ADR-0040)

CREATE UNIQUE INDEX jobs_one_final_idx ON jobs (author, offering, activity, exercise) WHERE kind = 'final';

-- Nothing to judge: no file holds code, no choice is picked
CREATE FUNCTION judgeable(work jsonb)
RETURNS boolean
LANGUAGE sql IMMUTABLE STRICT
RETURN jsonb_path_exists(work, '$ ? (exists(@.files[*] ? (@.source != "")) || exists(@.selected[*]))');

-- A row of the activity has closed, the student's own row may not have
CREATE FUNCTION final_candidates()
RETURNS TABLE (offering text, activity text, author uuid)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp
BEGIN ATOMIC
    SELECT DISTINCT drafts.offering::text, drafts.activity::text, drafts.author
    FROM public.drafts
    WHERE public.judgeable(drafts.work)
        AND EXISTS (
            SELECT FROM public.schedules
            WHERE schedules.offering = drafts.offering AND schedules.activity = drafts.activity
                AND schedules.closes_at <= now()
        )
        AND NOT EXISTS (
            SELECT FROM public.jobs
                WHERE jobs.kind = 'final' AND jobs.author = drafts.author AND jobs.offering = drafts.offering
                AND jobs.activity = drafts.activity AND jobs.exercise = drafts.exercise
        );
END;

CREATE FUNCTION enqueue_final(offering text, activity text, author uuid)
RETURNS integer
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp
BEGIN ATOMIC
    WITH queued AS (
        -- Saved before the close: the judge accepts it as submitted in time
        INSERT INTO public.jobs (contract, kind, offering, activity, exercise, author, work, enqueued_at)
        SELECT 1, 'final', drafts.offering, drafts.activity, drafts.exercise, drafts.author, drafts.work, drafts.saved_at
        FROM public.drafts
        WHERE drafts.offering = enqueue_final.offering AND drafts.activity = enqueue_final.activity
            AND drafts.author = enqueue_final.author AND public.judgeable(drafts.work)
        ON CONFLICT (author, offering, activity, exercise) WHERE kind = 'final' DO NOTHING
        RETURNING 1
    )
    SELECT count(*)::integer FROM queued;
END;

REVOKE EXECUTE ON FUNCTION final_candidates(), enqueue_final(text, text, uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION final_candidates(), enqueue_final(text, text, uuid) TO judge;
