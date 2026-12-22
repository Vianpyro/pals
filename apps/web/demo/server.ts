// The API's behaviour in the browser, since GitHub Pages serves only files.
// `typeof Api` below makes the type checker catch any drift from the real client (packages/ui).
import type { Identity } from "@pals/contracts/Identity";
import type { ResultRow } from "@pals/contracts/ResultRow";
import type { SpaceEntry } from "@pals/contracts/SpaceEntry";
import type { ThemePreference } from "@pals/contracts/ThemePreference";
import type { Work } from "@pals/contracts/Work";
import type * as Api from "@pals/ui/api";
import type { Listeners } from "@pals/ui/events";
import { accountOf, capabilitiesOf, type Quiz } from "./classroom.ts";
import type { Activity, Exercise } from "./content.ts";
import { readDraft, writeDraft } from "./drafts.ts";
import { createRecords } from "./records.ts";
import { createRuns, type RunCase } from "./runs.ts";
import type { KeyValues } from "./storage.ts";

/** Shown on the page. A demo account, never anyone's real password. */
export const PASSWORD = "pals-dev";

type Content = { space: SpaceEntry; activities: readonly Activity[]; exercises: readonly Exercise[]; quiz: Quiz };

const ok = <T>(value: T): Api.Outcome<T> => ({ ok: true, value });
const refused = (status: number): Api.Outcome<never> => ({ ok: false, failure: { kind: "status", status } });

const findActivity = (content: Content, space: string, id: string) =>
    space === content.space.id ? content.activities.find((known) => known.id === id) : undefined;

// Every exercise is reached through an activity that shows it (ADR-0044)
const findExercise = (content: Content, space: string, activity: string, id: string) =>
    findActivity(content, space, activity)?.exercises.includes(id) ? content.exercises.find((known) => known.id === id) : undefined;

// A key of its own, because the drafts kept before held a source, not a work
const themeKey = (student: string) => `theme:${student}`;

const draftKey = (student: string, space: string, activity: string, id: string) =>
    `draft-work:${student}:${space}:${activity}:${id}`;

// Pyodide runs a single Python file of the pack; a blank one is refused, as by the API
function program(work: Work): string | undefined {
    if (work.type !== "code" || work.language_pack !== "python" || work.files.length !== 1) return undefined;
    const [{ path, source }] = work.files;
    return path === "main.py" && source !== "" ? source : undefined;
}

const DAY_MS = 24 * 60 * 60 * 1000;

// The columns of apps/api/src/export.rs; the demo's people need no quoting
const line = (row: ResultRow) =>
    row.kind === "member"
        ? `${row.provider},${row.subject},${row.name ?? ""},${row.email ?? ""},${row.status === "graded" ? row.grade : ""},${row.status}`
        : `${row.provider},,,${row.email},,${row.status}`;
const csv = (rows: readonly ResultRow[]) => ["provider,subject,name,email,grade,status", ...rows.map(line)].map((row) => `${row}\r\n`).join("");

export function createServer(
    storage: KeyValues,
    content: Content,
    runCase: RunCase,
    newId: () => string = () => crypto.randomUUID(),
    now: () => number = Date.now,
): { api: typeof Api; followRuns: (listeners: Listeners) => { close: () => void }; onSignedOut: (listener: () => void) => void } {
    const records = createRecords(storage);
    const runs = createRuns(records, runCase, newId);

    let signedOut = () => {};

    function signedIn<T>(answer: (student: string) => Api.Outcome<T>): Api.Outcome<T> {
        const student = records.read<Identity>("session")?.subject;
        if (student !== undefined) return answer(student);
        // Deferred because `resultsFile` is called while the page renders, when Svelte allows no state change
        queueMicrotask(() => signedOut());
        return refused(401);
    }

    /** Refuses in the API's order, a missing session before a missing exercise. */
    const gate = <T>(
        space: string,
        activity: string,
        id: string,
        answer: (student: string, exercise: Exercise) => Api.Outcome<T>,
    ) =>
        signedIn((student) => {
            const exercise = findExercise(content, space, activity, id);
            return exercise ? answer(student, exercise) : refused(404);
        });

    // Whoever opens the quiz's results sees its last grades arrive, however long the page was open
    let firstRead: number | undefined;

    function grades(account: string, space: string, id: string): Api.Outcome<ResultRow[]> {
        const { role, group } = accountOf(account);
        const held = capabilitiesOf(role);
        if (space !== content.space.id || !held.includes("view_results")) return refused(403);
        const graded = id === content.quiz.id;
        if (!graded && !findActivity(content, space, id)) return refused(404);
        firstRead ??= now();
        const rows = content.quiz.grades(now() - firstRead).filter((row) => held.includes("all_groups") || row.group === group);
        // Only an activity with a scale is graded (packages/content), and the examples are practice
        return ok(graded ? rows : rows.map(({ kind, provider, subject, name, email, group }) => ({ kind, provider, subject, name, email, group, status: "ungraded" as const })));
    }

    const api: typeof Api = {
        // Its own accounts only, since no OpenID provider can answer a page with no server
        signInOptions: async () => ok({ directory: { slug: "demo", label: "Démo" }, openid: [] }),
        openIdStart: () => "#",

        async signIn({ id, password }) {
            if (password !== PASSWORD) return refused(401);
            const identity: Identity = { provider: "demo", subject: id, name: null, email: null };
            records.write("session", identity);
            return ok(identity);
        },

        async signOut() {
            records.remove("session");
            signedOut();
            return ok(undefined);
        },

        preferences: async () => signedIn((student) => ok({ theme: records.read<ThemePreference>(themeKey(student)) ?? "system" })),
        chooseTheme: async (theme) => signedIn((student) => (records.write(themeKey(student), theme) ? ok(undefined) : refused(500))),

        // Every demo account belongs to its one space
        spaces: async () => signedIn(() => ok([content.space])),
        capabilities: async (space) => signedIn((account) => ok(space === content.space.id ? capabilitiesOf(accountOf(account).role) : [])),
        results: async (space, id) => signedIn((account) => grades(account, space, id)),
        // shortcut: the grades as the page opened, not as they are on the click, until the demo has a service worker
        resultsFile(space, id) {
            const outcome = signedIn((account) => grades(account, space, id));
            return `data:text/csv;charset=utf-8,${encodeURIComponent(csv(outcome.ok ? outcome.value : []))}`;
        },

        catalog: async (space) =>
            signedIn(() => {
                if (space !== content.space.id) return refused(404);
                const { id, title } = content.quiz;
                const ago = (days: number) => new Date(now() - days * DAY_MS).toISOString();
                return ok([
                    ...content.activities.map((activity) => ({ id: activity.id, title: activity.title, open: true, access: "write" as const, opens_at: null, closes_at: null })),
                    { id, title, open: false, access: null, opens_at: ago(2), closes_at: ago(1) },
                ]);
            }),

        exercises: async (space, id) =>
            signedIn(() => {
                if (space === content.space.id && id === content.quiz.id) return refused(403);
                const activity = findActivity(content, space, id);
                if (!activity) return refused(404);
                // In the activity's order, not the content's
                return ok(activity.exercises.flatMap((id) => content.exercises.filter((known) => known.id === id)).map(({ id, title }) => ({ id, title })));
            }),

        statement: async (space, activity, id) => gate(space, activity, id, (_, exercise) => ok(exercise.statement)),

        visibleCases: async (space, activity, id) =>
            gate(space, activity, id, (_, exercise) =>
                ok(exercise.cases.filter(({ visible }) => visible).map(({ title, input, expected }) => ({ title, input, expected }))),
            ),

        history: async (space, activity, id) => gate(space, activity, id, (student) => ok(runs.of({ student, space, exercise: id }))),

        draft: async (space, activity, id) => gate(space, activity, id, (student) => ok(readDraft(records, draftKey(student, space, activity, id)))),

        saveDraft: async (space, activity, id, write) =>
            gate(space, activity, id, (student) => {
                const saved = writeDraft(records, draftKey(student, space, activity, id), write);
                // 422 is how the API refuses a draft that is too large, and the page says so
                return saved ? ok(saved) : refused(422);
            }),

        submit: async ({ space, activity, exercise: id, work }) =>
            gate(space, activity, id, (student, exercise) => {
                const source = program(work);
                if (source === undefined) return refused(422);
                return ok({ id: runs.start({ student, space, exercise: id }, { list: exercise.cases, compare: exercise.compare }, source) });
            }),

        progress: async (id) =>
            signedIn((student) => {
                const run = runs.find(student, id);
                return run ? ok(run) : refused(404);
            }),
    };

    // The stream never stops, so the page never falls back to polling and `onClosed` is never called
    return {
        api,
        followRuns: (listeners) => runs.follow(listeners),
        /** On signing out, and on any call with no session, which may have ended in another tab */
        onSignedOut: (listener) => void (signedOut = listener),
    };
}
