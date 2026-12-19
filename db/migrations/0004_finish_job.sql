-- The judge has no direct access to jobs and finishes them only through these functions (ADR-0001)

CREATE FUNCTION finish_job(job uuid, verdicts case_verdict[])
RETURNS boolean
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp
BEGIN ATOMIC
    WITH finished AS (
        UPDATE public.jobs
        SET state = 'done', finished_at = now(), result = jsonb_build_object('cases', to_jsonb(verdicts))
        WHERE jobs.id = job AND jobs.state = 'running' AND cardinality(verdicts) > 0
        RETURNING 1
    )
    SELECT count(*) = 1 FROM finished;
END;

REVOKE EXECUTE ON FUNCTION finish_job(uuid, case_verdict[]) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION finish_job(uuid, case_verdict[]) TO judge;

-- A unit test's name, and a failed assertion's message, stay with the verdicts for staff (ADR-0045)
CREATE FUNCTION finish_tests(job uuid, names text[], verdicts case_verdict[], messages text[])
RETURNS boolean
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp
BEGIN ATOMIC
    WITH finished AS (
        UPDATE public.jobs
        SET state = 'done', finished_at = now(), result = jsonb_build_object(
            'cases', to_jsonb(verdicts),
            'tests', (
                SELECT jsonb_agg(jsonb_strip_nulls(jsonb_build_object('name', name, 'verdict', verdict, 'message', message)) ORDER BY position)
                FROM unnest(names, verdicts, messages) WITH ORDINALITY AS test(name, verdict, message, position)
            )
        )
        WHERE jobs.id = job AND jobs.state = 'running' AND cardinality(verdicts) > 0
            AND cardinality(names) = cardinality(verdicts) AND cardinality(messages) = cardinality(verdicts)
        RETURNING 1
    )
    SELECT count(*) = 1 FROM finished;
END;

REVOKE EXECUTE ON FUNCTION finish_tests(uuid, text[], case_verdict[], text[]) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION finish_tests(uuid, text[], case_verdict[], text[]) TO judge;

CREATE FUNCTION report_case(job uuid, case_position integer, verdict case_verdict, actual text, truncated boolean)
RETURNS boolean
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp
BEGIN ATOMIC
    WITH reported AS (
        INSERT INTO public.job_cases (job, position, verdict, actual, truncated)
        SELECT jobs.id, case_position, report_case.verdict, report_case.actual, report_case.truncated
        FROM public.jobs
        WHERE jobs.id = report_case.job AND jobs.state = 'running'
        ON CONFLICT ON CONSTRAINT job_cases_pkey DO UPDATE
        SET verdict = EXCLUDED.verdict, actual = EXCLUDED.actual, truncated = EXCLUDED.truncated
        RETURNING 1
    )
    SELECT count(*) = 1 FROM reported;
END;

REVOKE EXECUTE ON FUNCTION report_case(uuid, integer, case_verdict, text, boolean) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION report_case(uuid, integer, case_verdict, text, boolean) TO judge;

CREATE FUNCTION report_test(job uuid, case_position integer, name text, verdict case_verdict, message text)
RETURNS boolean
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp
BEGIN ATOMIC
    WITH reported AS (
        INSERT INTO public.job_cases (job, position, verdict, name, message)
        SELECT jobs.id, case_position, report_test.verdict, report_test.name, report_test.message
        FROM public.jobs
        WHERE jobs.id = report_test.job AND jobs.state = 'running'
        ON CONFLICT ON CONSTRAINT job_cases_pkey DO UPDATE
        SET verdict = EXCLUDED.verdict, name = EXCLUDED.name, message = EXCLUDED.message
        RETURNING 1
    )
    SELECT count(*) = 1 FROM reported;
END;

REVOKE EXECUTE ON FUNCTION report_test(uuid, integer, text, case_verdict, text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION report_test(uuid, integer, text, case_verdict, text) TO judge;

CREATE FUNCTION report_build(job uuid, outcome build_outcome, diagnostics text, truncated boolean)
RETURNS boolean
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp
BEGIN ATOMIC
    WITH reported AS (
        INSERT INTO public.job_builds (job, outcome, diagnostics, truncated)
        SELECT jobs.id, report_build.outcome, report_build.diagnostics, report_build.truncated
        FROM public.jobs
        WHERE jobs.id = report_build.job AND jobs.state = 'running'
        ON CONFLICT ON CONSTRAINT job_builds_pkey DO UPDATE
        SET outcome = EXCLUDED.outcome, diagnostics = EXCLUDED.diagnostics, truncated = EXCLUDED.truncated
        RETURNING 1
    )
    SELECT count(*) = 1 FROM reported;
END;

REVOKE EXECUTE ON FUNCTION report_build(uuid, build_outcome, text, boolean) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION report_build(uuid, build_outcome, text, boolean) TO judge;
