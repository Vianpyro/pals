// The API's routes, typed by the Rust contracts (packages/contracts, written by ts-rs).
// Nothing here throws. Each call returns what happened, so the page decides what the student sees
// for every failure instead of letting one escape as an unhandled rejection.
import type { Capability } from "@pals/contracts/Capability";
import type { CatalogEntry } from "@pals/contracts/CatalogEntry";
import type { Credentials } from "@pals/contracts/Credentials";
import type { Draft } from "@pals/contracts/Draft";
import type { DraftSaved } from "@pals/contracts/DraftSaved";
import type { DraftWrite } from "@pals/contracts/DraftWrite";
import type { ExerciseEntry } from "@pals/contracts/ExerciseEntry";
import type { Id } from "@pals/contracts/Id";
import type { Identity } from "@pals/contracts/Identity";
import type { Preferences } from "@pals/contracts/Preferences";
import type { ProviderSlug } from "@pals/contracts/ProviderSlug";
import type { Run } from "@pals/contracts/Run";
import type { RunStatus } from "@pals/contracts/RunStatus";
import type { SignInOptions } from "@pals/contracts/SignInOptions";
import type { SpaceEntry } from "@pals/contracts/SpaceEntry";
import type { ResultRow } from "@pals/contracts/ResultRow";
import type { Submission } from "@pals/contracts/Submission";
import type { Submitted } from "@pals/contracts/Submitted";
import type { ThemePreference } from "@pals/contracts/ThemePreference";
import type { VisibleCase } from "@pals/contracts/VisibleCase";

// Same origin as the page, since nginx sends /api/ to the API and the session cookie goes with every call
const BASE = "/api";

export type Failure =
    /** The API answered an error, such as 401 when the session is over or 502 while it restarts behind nginx. */
    | { kind: "status"; status: number }
    /** No answer at all, because the network is down or the answer broke off. */
    | { kind: "unreachable" };

export type Outcome<T> = { ok: true; value: T } | { ok: false; failure: Failure };

// The body is the API's own JSON, typed by its contracts and kept compatible across one release
// (tests/contracts/compatible.sh), so it is trusted as is rather than checked field by field.
const json = <T>(response: Response) => response.json() as Promise<T>;
const text = (response: Response) => response.text();
const nothing = async () => undefined;

/** `answers` are the error statuses that `read` turns into a value, as the route documents them. */
async function call<T>(
    method: string,
    path: string,
    read: (response: Response) => Promise<T>,
    body?: unknown,
    answers: readonly number[] = [],
): Promise<Outcome<T>> {
    try {
        const response = await fetch(BASE + path, {
            method,
            ...(body === undefined ? {} : { headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) }),
        });
        if (!response.ok && !answers.includes(response.status)) {
            return { ok: false, failure: { kind: "status", status: response.status } };
        }
        return { ok: true, value: await read(response) };
    } catch {
        return { ok: false, failure: { kind: "unreachable" } };
    }
}

const activity = (space: Id, id: Id) => `/spaces/${encodeURIComponent(space)}/activities/${encodeURIComponent(id)}`;
// Every exercise is reached through an activity (ADR-0044)
const exercise = (space: Id, from: Id, id: Id) => `${activity(space, from)}/exercises/${encodeURIComponent(id)}`;

/** How this host signs people in, with its directory's form and one button per OpenID provider (ADR-0057) */
export const signInOptions = () => call("GET", "/sessions/providers", json<SignInOptions>);
export const signIn = (credentials: Credentials) => call("POST", "/sessions", json<Identity>, credentials);
/** Where an OpenID sign-in starts. The browser leaves for it and comes back to `returnTo` */
export const openIdStart = (slug: ProviderSlug, returnTo: string) =>
    `${BASE}/sessions/oidc/${encodeURIComponent(slug)}?return_to=${encodeURIComponent(returnTo)}`;
export const signOut = () => call("DELETE", "/sessions", nothing);

/** What the account chose for the interface. The answer also sets the theme cookie theme.js reads (ADR-0055). */
export const preferences = () => call("GET", "/preferences", json<Preferences>);
export const chooseTheme = (theme: ThemePreference) => call("PUT", "/preferences/theme", nothing, theme);

/** Every space the account owns or holds a role in, for its home page (ADR-0049) */
export const spaces = () => call("GET", "/spaces", json<SpaceEntry[]>);
export const catalog = (space: Id) =>
    call("GET", `/spaces/${encodeURIComponent(space)}/activities`, json<CatalogEntry[]>);
/** The exercises the student drew in an open activity, in their own order */
export const exercises = (space: Id, id: Id) => call("GET", activity(space, id), json<ExerciseEntry[]>);

/** What the session may do in the space, nothing outside it (ADR-0049) */
export const capabilities = (space: Id) =>
    call("GET", `/spaces/${encodeURIComponent(space)}/capabilities`, json<Capability[]>);
/** Each graded student's grade in an activity, for its staff; 403 for anyone else */
export const results = (space: Id, id: Id) => call("GET", `${activity(space, id)}/results`, json<ResultRow[]>);
/** The same grades as a CSV file, as a link so the browser downloads it with the session cookie */
export const resultsFile = (space: Id, id: Id) => `${BASE}${activity(space, id)}/results.csv`;
export const statement = (space: Id, activity: Id, id: Id) => call("GET", `${exercise(space, activity, id)}/statement`, text);
/** In the judge's order, so a case result's position is its index here. 404 for a release published before them. */
export const visibleCases = (space: Id, activity: Id, id: Id) => call("GET", `${exercise(space, activity, id)}/cases`, json<VisibleCase[]>);
/** The student's own runs on an exercise, newest first */
export const history = (space: Id, activity: Id, id: Id) => call("GET", `${exercise(space, activity, id)}/submissions`, json<Run[]>);

/** The student's draft of an exercise, revision 0 with no work when never written (ADR-0038) */
export const draft = (space: Id, activity: Id, id: Id) => call("GET", `${exercise(space, activity, id)}/draft`, json<Draft>);

/** A draft write applied as a new revision, or refused because it was based on an older one. */
export type DraftSave = { kind: "saved"; revision: number } | { kind: "conflict"; current: Draft };

const savedOrCurrent = async (response: Response): Promise<DraftSave> =>
    response.status === 409
        ? { kind: "conflict", current: await json<Draft>(response) }
        : { kind: "saved", revision: (await json<DraftSaved>(response)).revision };

// A 409 is an answer, not a failure, because it carries the current draft for the student to choose from
export const saveDraft = (space: Id, activity: Id, id: Id, write: DraftWrite) =>
    call("PUT", `${exercise(space, activity, id)}/draft`, savedOrCurrent, write, [409]);

export const submit = (submission: Submission) => call("POST", "/submissions", json<Submitted>, submission);
export const progress = (run: string) => call("GET", `/submissions/${encodeURIComponent(run)}`, json<RunStatus>);
