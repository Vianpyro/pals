-- Extra time of a student with a disability (ESH). It is health-related, so no reason is ever stored (ADR-0020, ADR-0012)
-- A share of the length is a fraction so one-third is exact. Months and years are refused because their length depends on the date

CREATE TABLE accommodations (
    space identifier NOT NULL REFERENCES spaces ON DELETE CASCADE,
    account uuid NOT NULL REFERENCES accounts ON DELETE CASCADE,
    extra_numerator integer NULL,
    extra_denominator integer NULL CHECK (extra_denominator BETWEEN 1 AND 100),
    extra_fixed interval NULL CHECK (extra_fixed >= '0' AND extract(month FROM extra_fixed) = 0 AND extract(year FROM extra_fixed) = 0),
    start_shift interval NOT NULL DEFAULT '0' CHECK (start_shift >= '0' AND extract(month FROM start_shift) = 0 AND extract(year FROM start_shift) = 0),

    PRIMARY KEY (space, account),
    CONSTRAINT accommodations_whole_fraction CHECK ((extra_numerator IS NULL) = (extra_denominator IS NULL)),
    CONSTRAINT accommodations_fraction_at_most_four CHECK (extra_numerator BETWEEN 0 AND 4 * extra_denominator),
    CONSTRAINT accommodations_one_extra_time CHECK (num_nonnulls(extra_numerator, extra_fixed) = 1)
);

-- API: only the row of the session's own account, and only while the session is valid
CREATE FUNCTION session_accommodation(token_hash bytea, space text)
RETURNS TABLE (extra_numerator integer, extra_denominator integer, extra_fixed_secs bigint, start_shift_secs bigint)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp
BEGIN ATOMIC
    SELECT a.extra_numerator, a.extra_denominator, extract(epoch FROM a.extra_fixed)::bigint, extract(epoch FROM a.start_shift)::bigint
    FROM public.accommodations a
    JOIN public.sessions s ON s.account = a.account
    WHERE s.token_hash = session_accommodation.token_hash
        AND s.expires_at > now()
        AND a.space = session_accommodation.space;
END;

-- Judge: any author's row, to enqueue finals and double-check them
CREATE FUNCTION accommodation_of(space text, account uuid)
RETURNS TABLE (extra_numerator integer, extra_denominator integer, extra_fixed_secs bigint, start_shift_secs bigint)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp
BEGIN ATOMIC
    SELECT a.extra_numerator, a.extra_denominator, extract(epoch FROM a.extra_fixed)::bigint, extract(epoch FROM a.start_shift)::bigint
    FROM public.accommodations a
    WHERE a.space = accommodation_of.space AND a.account = accommodation_of.account;
END;

REVOKE EXECUTE ON FUNCTION session_accommodation(bytea, text), accommodation_of(text, uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION session_accommodation(bytea, text) TO api;
GRANT EXECUTE ON FUNCTION accommodation_of(text, uuid) TO judge;
