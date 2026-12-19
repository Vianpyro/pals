-- At the close, each saved draft becomes the student's final submission (ADR-0040)

CREATE UNIQUE INDEX jobs_one_final_idx ON jobs (author, space, activity, exercise) WHERE kind = 'final';

-- False when no file holds code and no choice is picked
CREATE FUNCTION judgeable(work jsonb)
RETURNS boolean
LANGUAGE sql IMMUTABLE STRICT
RETURN jsonb_path_exists(work, '$ ? (exists(@.files[*] ? (@.source != "")) || exists(@.selected[*]))');

-- Each activity with a judgeable draft and no final yet, and its authors. The judge applies the window rule (ADR-0044)
CREATE FUNCTION final_candidates()
RETURNS TABLE (space text, course text, activity text, authors uuid[])
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp
BEGIN ATOMIC
    SELECT drafts.space::text, spaces.course::text, drafts.activity::text, array_agg(DISTINCT drafts.author)
    FROM public.drafts
    JOIN public.spaces ON spaces.id = drafts.space
    WHERE public.judgeable(drafts.work)
        AND EXISTS (
            SELECT FROM public.schedules
            WHERE schedules.space = drafts.space AND schedules.activity = drafts.activity
                AND schedules.opens_at <= now()
        )
        AND NOT EXISTS (
            SELECT FROM public.jobs
                WHERE jobs.kind = 'final' AND jobs.author = drafts.author AND jobs.space = drafts.space
                AND jobs.activity = drafts.activity AND jobs.exercise = drafts.exercise
        )
    GROUP BY drafts.space, spaces.course, drafts.activity;
END;

CREATE FUNCTION enqueue_final(space text, activity text, release text, author uuid)
RETURNS integer
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp
BEGIN ATOMIC
    WITH queued AS (
        -- Enqueued at its save time, so the judge accepts it as submitted before the close
        INSERT INTO public.jobs (contract, kind, space, activity, exercise, release, author, work, enqueued_at)
        SELECT 1, 'final', drafts.space, drafts.activity, drafts.exercise, enqueue_final.release, drafts.author, drafts.work, drafts.saved_at
        FROM public.drafts
        WHERE drafts.space = enqueue_final.space AND drafts.activity = enqueue_final.activity
            AND drafts.author = enqueue_final.author AND public.judgeable(drafts.work)
        ON CONFLICT (author, space, activity, exercise) WHERE kind = 'final' DO NOTHING
        RETURNING 1
    )
    SELECT count(*)::integer FROM queued;
END;

REVOKE EXECUTE ON FUNCTION final_candidates(), enqueue_final(text, text, text, uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION final_candidates(), enqueue_final(text, text, text, uuid) TO judge;
