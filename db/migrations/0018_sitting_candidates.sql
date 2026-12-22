-- Each activity with a sitting, and the members of its space. The judge applies the window rule (ADR-0048)
CREATE FUNCTION sitting_candidates()
RETURNS TABLE (space text, course text, activity text, members uuid[])
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp
BEGIN ATOMIC
    SELECT sat.space::text, spaces.course::text, sat.activity::text,
        ARRAY(SELECT DISTINCT member_roles.account FROM public.member_roles WHERE member_roles.space = sat.space)
    FROM (SELECT DISTINCT sittings.space, sittings.activity FROM public.sittings) AS sat
    JOIN public.spaces ON spaces.id = sat.space;
END;

REVOKE EXECUTE ON FUNCTION sitting_candidates() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION sitting_candidates() TO judge;
