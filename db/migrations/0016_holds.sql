-- The owner holds every capability; a member, those of their roles (ADR-0049)

CREATE FUNCTION holds(space text, account uuid, capability capability)
RETURNS boolean
LANGUAGE sql STABLE
RETURN EXISTS (
        SELECT FROM public.spaces
        WHERE spaces.id = holds.space AND spaces.owner = holds.account
    )
    OR EXISTS (
        SELECT FROM public.member_roles JOIN public.role_capabilities USING (space, role)
        WHERE member_roles.space = holds.space AND member_roles.account = holds.account
            AND role_capabilities.capability = holds.capability
    );

REVOKE EXECUTE ON FUNCTION holds(text, uuid, capability) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION holds(text, uuid, capability) TO api;
