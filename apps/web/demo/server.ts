// What the API does, in the browser: the demo has no server (GitHub Pages serves files).
// `typeof Api` below makes the type checker refuse any drift from the real client (packages/ui).
import type { Identity } from "@log791/contracts/Identity";
import type { Work } from "@log791/contracts/Work";
import type * as Api from "@log791/ui/api";
import type { Listeners } from "@log791/ui/events";
import type { Exercise } from "./content.ts";
import { readDraft, writeDraft } from "./drafts.ts";
import { createRecords } from "./records.ts";
import { createRuns, type RunCase } from "./runs.ts";
import type { KeyValues } from "./storage.ts";

/** Shown on the page: a demo account, never anyone's real password. */
export const PASSWORD = "log791-dev";

type Content = { offering: string; exercises: readonly Exercise[] };

const ok = <T>(value: T): Api.Outcome<T> => ({ ok: true, value });
const refused = (status: number): Api.Outcome<never> => ({ ok: false, failure: { kind: "status", status } });

const findExercise = (content: Content, offering: string, id: string) =>
    offering === content.offering ? content.exercises.find((known) => known.id === id) : undefined;

// A key of its own: the drafts kept before held a source, not a work
const draftKey = (student: string, offering: string, id: string) => `draft-work:${student}:${offering}:${id}`;

// What Pyodide runs: one Python file, the pack's; a blank one is refused, as by the API
function program(work: Work): string | undefined {
    if (work.type !== "code" || work.language_pack !== "python" || work.files.length !== 1) return undefined;
    const [{ path, source }] = work.files;
    return path === "main.py" && source !== "" ? source : undefined;
}

export function createServer(
    storage: KeyValues,
    content: Content,
    runCase: RunCase,
    newId: () => string = () => crypto.randomUUID(),
): { api: typeof Api; followRuns: (listeners: Listeners) => { close: () => void } } {
    const records = createRecords(storage);
    const runs = createRuns(records, runCase, newId);

    function signedIn<T>(answer: (student: string) => Api.Outcome<T>): Api.Outcome<T> {
        const student = records.read<Identity>("session")?.id;
        return student === undefined ? refused(401) : answer(student);
    }

    /** Refuses as the API does: no session first, then no such exercise. */
    const gate = <T>(offering: string, id: string, answer: (student: string, exercise: Exercise) => Api.Outcome<T>) =>
        signedIn((student) => {
            const exercise = findExercise(content, offering, id);
            return exercise ? answer(student, exercise) : refused(404);
        });

    const api: typeof Api = {
        async signIn({ id, password }) {
            if (password !== PASSWORD) return refused(401);
            const identity: Identity = { id, name: null, email: null };
            records.write("session", identity);
            return ok(identity);
        },

        async signOut() {
            records.remove("session");
            return ok(undefined);
        },

        catalog: async (offering) =>
            signedIn(() => {
                if (offering !== content.offering) return refused(404);
                return ok(content.exercises.map(({ id }) => ({ id, open: true, opens_at: null, closes_at: null })));
            }),

        statement: async (offering, id) => gate(offering, id, (_, exercise) => ok(exercise.statement)),

        visibleCases: async (offering, id) =>
            gate(offering, id, (_, exercise) =>
                ok(exercise.cases.filter(({ visible }) => visible).map(({ title, input, expected }) => ({ title, input, expected }))),
            ),

        history: async (offering, id) => gate(offering, id, (student) => ok(runs.of({ student, offering, exercise: id }))),

        draft: async (offering, id) => gate(offering, id, (student) => ok(readDraft(records, draftKey(student, offering, id)))),

        saveDraft: async (offering, id, write) =>
            gate(offering, id, (student) => {
                const saved = writeDraft(records, draftKey(student, offering, id), write);
                // 422 is how the API refuses a draft that is too large, and the page says so
                return saved ? ok(saved) : refused(422);
            }),

        submit: async ({ offering, exercise: id, work }) =>
            gate(offering, id, (student, exercise) => {
                const source = program(work);
                if (source === undefined) return refused(422);
                return ok({ id: runs.start({ student, offering, exercise: id }, exercise.cases, source) });
            }),

        progress: async (id) =>
            signedIn((student) => {
                const run = runs.find(student, id);
                return run ? ok(run) : refused(404);
            }),
    };

    // The stream never stops, so the page never falls back to polling: `onClosed` is not called
    return { api, followRuns: (listeners) => runs.follow(listeners) };
}
