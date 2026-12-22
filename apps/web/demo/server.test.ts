import { groupOf, person } from "../src/lib/results.ts";
import assert from "node:assert/strict";
import { test } from "node:test";
import type { CaseResult } from "@pals/contracts/CaseResult";
import type { Run } from "@pals/contracts/Run";
import type { Work } from "@pals/contracts/Work";
import type { Listeners } from "@pals/ui/events";
import { quiz } from "./classroom.ts";
import type { Activity, Exercise } from "./content.ts";
import type { Outcome as CaseOutcome } from "./judging.ts";
import { createServer, PASSWORD } from "./server.ts";
import { memoryStorage } from "./storage.ts";

const SPACE = "log200";
const LOG200 = { id: SPACE, course: "log200", term: "a26", title: "Structures de données et algorithmes" };
const sum: Exercise = { id: "sum", title: "Somme de deux entiers", statement: "# Somme", cases: [{ title: "Basic", input: "1 2\n", expected: "3\n", visible: true }], compare: "lines" };
const practice: Activity = { id: "sum", title: "Somme", exercises: ["sum"] };

type Run_ = (source: string, input: string) => Promise<CaseOutcome>;
const rightAnswer: Run_ = async () => ({ kind: "exited", success: true, stdout: "3\n" });

const noon = Date.parse("2026-01-15T17:00:00Z");

function server({ storage = memoryStorage(), run = rightAnswer, activities = [practice], exercises = [sum], now = () => noon } = {}) {
    let ids = 0;
    return createServer(storage, { space: LOG200, activities, exercises, quiz }, run, () => `run-${++ids}`, now);
}

async function signedIn({ id = "etudiant1", ...options }: { id?: string } & Parameters<typeof server>[0] = {}) {
    const created = server(options);
    await created.api.signIn({ id, password: PASSWORD });
    return created;
}

const value = <T>(outcome: { ok: true; value: T } | { ok: false }): T => {
    assert.ok(outcome.ok);
    return outcome.value;
};
const refused = (status: number) => ({ ok: false, failure: { kind: "status", status } });
const code = (source: string): Work => ({ type: "code", language_pack: "python", files: [{ path: "main.py", source }] });
const submission = { space: SPACE, activity: "sum", exercise: "sum", work: code("print(3)") };

const ignore: Listeners = { onRun: () => {}, onBuild: () => {}, onCase: () => {}, onClosed: () => {} };

function follow(created: ReturnType<typeof server>) {
    const seen: Run[] = [];
    const cases: CaseResult[] = [];
    const events: string[] = [];
    const done = new Promise<void>((resolve) => {
        created.followRuns({
            ...ignore,
            onRun: (run) => {
                seen.push(run);
                events.push(run.state);
                if (run.state === "done" || run.state === "failed") resolve();
            },
            onCase: (result) => {
                cases.push(result);
                events.push(`case ${result.position}`);
            },
        });
    });
    return { seen, cases, events, done };
}

test("everything but signing in asks for a session", async () => {
    const { api } = server();
    assert.deepEqual(await api.spaces(), refused(401));
    assert.deepEqual(await api.catalog(SPACE), refused(401));
    assert.deepEqual(await api.capabilities(SPACE), refused(401));
    assert.deepEqual(await api.results(SPACE, "sum"), refused(401));
    assert.deepEqual(await api.statement(SPACE, "sum", "sum"), refused(401));
    assert.deepEqual(await api.visibleCases(SPACE, "sum", "sum"), refused(401));
    assert.deepEqual(await api.history(SPACE, "sum", "sum"), refused(401));
    assert.deepEqual(await api.draft(SPACE, "sum", "sum"), refused(401));
    assert.deepEqual(await api.saveDraft(SPACE, "sum", "sum", { base: 0, work: code("") }), refused(401));
    assert.deepEqual(await api.submit(submission), refused(401));
    assert.deepEqual(await api.progress("run-1"), refused(401));
    assert.deepEqual(await api.preferences(), refused(401));
    assert.deepEqual(await api.chooseTheme("dark"), refused(401));
});

test("signs in with the demo's password only, and out again", async () => {
    const { api } = server();
    assert.deepEqual(await api.signIn({ id: "etudiant1", password: "wrong" }), refused(401));
    assert.deepEqual(value(await api.signIn({ id: "etudiant1", password: PASSWORD })), {
        provider: "demo",
        subject: "etudiant1",
        name: null,
        email: null,
    });
    assert.ok((await api.catalog(SPACE)).ok);

    assert.ok((await api.signOut()).ok);
    assert.deepEqual(await api.catalog(SPACE), refused(401));
});

test("never keeps the password", async () => {
    const storage = memoryStorage();
    const written: string[] = [];
    const { setItem } = storage;
    storage.setItem = (key, data) => {
        written.push(key + data);
        setItem(key, data);
    };
    await server({ storage }).api.signIn({ id: "etudiant1", password: PASSWORD });
    assert.equal(written.filter((entry) => entry.includes(PASSWORD)).length, 0);
});

test("the end of a session is told, be it here or in another tab", async () => {
    const storage = memoryStorage();
    const { api, onSignedOut } = await signedIn({ storage });
    let told = 0;
    onSignedOut(() => told++);
    await api.catalog(SPACE);
    await api.signIn({ id: "etudiant1", password: "wrong" });
    assert.equal(told, 0);

    await api.signOut();
    assert.equal(told, 1);

    await api.signIn({ id: "etudiant1", password: PASSWORD });
    await server({ storage }).api.signOut();
    assert.equal(told, 1);
    await api.catalog(SPACE);
    assert.equal(told, 2);
});

test("the session survives a reload", async () => {
    const storage = memoryStorage();
    await signedIn({ storage });
    assert.ok((await server({ storage }).api.catalog(SPACE)).ok);
});

test("lists its one space to every account", async () => {
    const { api } = await signedIn({ id: "auxiliaire1" });
    assert.deepEqual(value(await api.spaces()), [LOG200]);
});

test("lists the space's open activities and its closed quiz, their exercises and statements", async () => {
    const { api } = await signedIn();
    const [practised, closed, ...others] = value(await api.catalog(SPACE));
    assert.deepEqual(practised, { id: "sum", title: "Somme", open: true, access: "write", opens_at: null, closes_at: null });
    assert.equal(closed.open, false);
    assert.ok(Date.parse(closed.closes_at ?? "") < noon);
    assert.deepEqual(others, []);
    assert.deepEqual(await api.exercises(SPACE, quiz.id), refused(403));
    assert.deepEqual(value(await api.exercises(SPACE, "sum")), [{ id: "sum", title: "Somme de deux entiers" }]);
    assert.equal(value(await api.statement(SPACE, "sum", "sum")), "# Somme");
});

test("a student only runs, so reads no results", async () => {
    const { api } = await signedIn();
    assert.deepEqual(await api.capabilities(SPACE), { ok: true, value: ["run"] });
    assert.deepEqual(await api.capabilities("log121"), { ok: true, value: [] });
    assert.deepEqual(await api.results(SPACE, quiz.id), refused(403));
});

test("a TA and an instructor read their own group's results, the coordinator everyone's", async () => {
    const read = async (id: string) => value(await (await signedIn({ id })).api.results(SPACE, quiz.id));
    const groups = async (id: string) => [...new Set((await read(id)).map(groupOf))];
    assert.deepEqual(await groups("auxiliaire1"), ["g01"]);
    assert.deepEqual(await groups("enseignant1"), ["g02"]);
    assert.ok((await groups("coordonnateur1")).length > 2);
    assert.equal((await read("coordonnateur1")).length, quiz.grades(0).length);
});

test("grades arrive while the staff reads them, from the first read on", async () => {
    let time = noon;
    const { api } = await signedIn({ id: "coordonnateur1", now: () => time });
    const pending = async () => value(await api.results(SPACE, quiz.id)).filter(({ status }) => status === "pending").length;
    time += 3_600_000;
    const start = await pending();
    assert.ok(start > 0);
    time += 3_600_000;
    assert.equal(await pending(), 0);
});

test("practice is never graded, and an unknown activity has no results", async () => {
    const { api } = await signedIn({ id: "enseignant1" });
    assert.ok(value(await api.results(SPACE, "sum")).every(({ status }) => status === "ungraded"));
    assert.deepEqual(await api.results(SPACE, "missing"), refused(404));
    assert.deepEqual(await api.results("other", "sum"), refused(403));
});

test("the results' file holds what the table shows, as the API writes it", async () => {
    const { api } = await signedIn({ id: "auxiliaire1" });
    const rows = value(await api.results(SPACE, quiz.id));
    const file = decodeURIComponent(api.resultsFile(SPACE, quiz.id).replace(/^data:[^,]+,/, ""));
    const [header, ...lines] = file.trimEnd().split("\r\n");
    assert.equal(header, "provider,subject,name,email,grade,status");
    assert.equal(lines.length, rows.length);
    const [first] = rows;
    assert.equal(first.kind, "member");
    assert.equal(lines[0], `demo,${person(first)},,,${first.status === "graded" ? first.grade : ""},${first.status}`);
});

test("shows an exercise's visible cases, never its hidden ones", async () => {
    const hidden = { title: "Hidden", input: "4 4\n", expected: "8\n", visible: false };
    const { api } = await signedIn({ exercises: [{ ...sum, cases: [...sum.cases, hidden] }] });
    assert.deepEqual(value(await api.visibleCases(SPACE, "sum", "sum")), [{ title: "Basic", input: "1 2\n", expected: "3\n" }]);
    assert.deepEqual(await api.visibleCases(SPACE, "missing", "missing"), refused(404));
});

test("an unknown space or exercise is not found", async () => {
    const { api } = await signedIn();
    assert.deepEqual(await api.catalog("other"), refused(404));
    assert.deepEqual(await api.exercises(SPACE, "missing"), refused(404));
    assert.deepEqual(await api.exercises("other", "sum"), refused(404));
    assert.deepEqual(await api.statement(SPACE, "constructor", "constructor"), refused(404));
    assert.deepEqual(await api.statement("other", "sum", "sum"), refused(404));
    assert.deepEqual(await api.statement(SPACE, "weekly", "sum"), refused(404));
    assert.deepEqual(await api.submit({ ...submission, activity: "missing", exercise: "missing" }), refused(404));
    assert.deepEqual(await api.progress("missing"), refused(404));
});

test("a draft starts empty at revision 0 and each write adds a revision", async () => {
    const { api } = await signedIn();
    assert.deepEqual(value(await api.draft(SPACE, "sum", "sum")), { revision: 0, work: null });
    assert.deepEqual(value(await api.saveDraft(SPACE, "sum", "sum", { base: 0, work: code("a") })), { kind: "saved", revision: 1 });
    assert.deepEqual(value(await api.saveDraft(SPACE, "sum", "sum", { base: 1, work: code("b") })), { kind: "saved", revision: 2 });
    assert.deepEqual(value(await api.draft(SPACE, "sum", "sum")), { revision: 2, work: code("b") });
});

test("a write based on an older revision is refused with the current draft, as from another tab", async () => {
    const storage = memoryStorage();
    const tab = await signedIn({ storage });
    const other = server({ storage });
    await other.api.saveDraft(SPACE, "sum", "sum", { base: 0, work: code("theirs") });

    const save = value(await tab.api.saveDraft(SPACE, "sum", "sum", { base: 0, work: code("mine") }));
    assert.deepEqual(save, { kind: "conflict", current: { revision: 1, work: code("theirs") } });
    assert.deepEqual(value(await tab.api.draft(SPACE, "sum", "sum")), { revision: 1, work: code("theirs") });
});

test("a draft the browser has no room for is refused, not lost silently", async () => {
    const storage = memoryStorage();
    const { api } = await signedIn({ storage });
    storage.setItem = () => {
        throw new DOMException("full", "QuotaExceededError");
    };
    assert.deepEqual(await api.saveDraft(SPACE, "sum", "sum", { base: 0, work: code("a") }), refused(422));
});

test("a draft kept before works is not read as one", async () => {
    const storage = memoryStorage();
    storage.setItem(`pals-demo:draft:etudiant1:${SPACE}:sum`, JSON.stringify({ revision: 3, source: "old" }));
    const { api } = await signedIn({ storage });
    assert.deepEqual(value(await api.draft(SPACE, "sum", "sum")), { revision: 0, work: null });
});

test("each student has their own drafts and runs", async () => {
    const storage = memoryStorage();
    const first = await signedIn({ storage });
    await first.api.saveDraft(SPACE, "sum", "sum", { base: 0, work: code("mine") });
    const followed = follow(first);
    await first.api.submit(submission);
    await followed.done;

    await first.api.signIn({ id: "etudiant2", password: PASSWORD });
    assert.deepEqual(value(await first.api.draft(SPACE, "sum", "sum")), { revision: 0, work: null });
    assert.deepEqual(value(await first.api.history(SPACE, "sum", "sum")), []);
});

test("each student keeps their own theme, the system's until chosen", async () => {
    const { api } = await signedIn();
    assert.deepEqual(value(await api.preferences()), { theme: "system" });
    value(await api.chooseTheme("dark"));
    assert.deepEqual(value(await api.preferences()), { theme: "dark" });

    await api.signIn({ id: "etudiant2", password: PASSWORD });
    assert.deepEqual(value(await api.preferences()), { theme: "system" });
});

test("a run goes from waiting through running to its verdict, in the stream and the history", async () => {
    const created = await signedIn();
    const { seen, done } = follow(created);

    const { id } = value(await created.api.submit(submission));
    await done;

    assert.deepEqual(
        seen.map(({ id: run, state }) => [run, state]),
        [
            [id, "waiting"],
            [id, "running"],
            [id, "done"],
        ],
    );
    assert.deepEqual(seen.at(-1), { ...seen.at(-1), state: "done", passed: true });
    const [listed] = value(await created.api.history(SPACE, "sum", "sum"));
    assert.equal(listed.state, "done");
    assert.equal(value(await created.api.progress(id)).state, "done");
});

test("an activity lists its exercises in its own order", async () => {
    const product = { ...sum, id: "product", title: "Produit" };
    const { api } = await signedIn({ activities: [{ ...practice, exercises: ["sum", "product"] }], exercises: [product, sum] });
    assert.deepEqual(value(await api.exercises(SPACE, "sum")).map(({ id }) => id), ["sum", "product"]);
});

test("each visible case reaches the stream as it ends, before the verdict, and no hidden one", async () => {
    const product: Exercise = {
        id: "product",
        title: "Produit",
        statement: "# Produit",
        cases: [
            { title: "Product", input: "2 3\n", expected: "6\n", visible: true },
            { title: "Ones", input: "1 1\n", expected: "1\n", visible: true },
            { title: "Larger", input: "4 5\n", expected: "20\n", visible: false },
        ],
        compare: "lines",
    };
    const activities = [{ id: "product", title: "Produit", exercises: ["product"] }];
    const created = await signedIn({ activities, exercises: [product], run: async () => ({ kind: "exited", success: true, stdout: "6\n" }) });
    const { cases, events, done } = follow(created);

    const { id } = value(await created.api.submit({ ...submission, activity: "product", exercise: "product" }));
    await done;

    assert.deepEqual(events, ["waiting", "running", "case 0", "case 1", "done"]);
    assert.deepEqual(cases, [
        { run: id, position: 0, kind: "output", verdict: "passed", actual: "6\n", truncated: false },
        { run: id, position: 1, kind: "output", verdict: "wrong-answer", actual: "6\n", truncated: false },
    ]);
});

test("a wrong program is judged as not passed", async () => {
    const created = await signedIn({ run: async () => ({ kind: "exited", success: true, stdout: "0\n" }) });
    const { seen, done } = follow(created);
    await created.api.submit(submission);
    await done;
    assert.deepEqual(seen.at(-1), { ...seen.at(-1), state: "done", passed: false });
});

test("a runtime that cannot run the program fails the run", async () => {
    const created = await signedIn({
        run: async () => {
            throw new Error("Pyodide did not load");
        },
    });
    const { seen, done } = follow(created);
    await created.api.submit(submission);
    await done;
    assert.equal(seen.at(-1)?.state, "failed");
});

test("the program and its input reach the runtime", async () => {
    const ran: [string, string][] = [];
    const created = await signedIn({
        run: async (source: string, input: string) => {
            ran.push([source, input]);
            return { kind: "exited", success: true, stdout: "3\n" } as const;
        },
    });
    const { done } = follow(created);
    await created.api.submit(submission);
    await done;
    assert.deepEqual(ran, [["print(3)", "1 2\n"]]);
});

test("a work Pyodide cannot run is refused, a blank one as by the API", async () => {
    const { api } = await signedIn();
    for (const work of [
        code(""),
        { type: "code", language_pack: "c", files: [{ path: "main.py", source: "print(3)" }] },
        { type: "code", language_pack: "python", files: [{ path: "prog.py", source: "print(3)" }] },
        {
            type: "code",
            language_pack: "python",
            files: [
                { path: "lib.py", source: "x = 1" },
                { path: "main.py", source: "print(3)" },
            ],
        },
        { type: "choice", selected: [0] },
    ] satisfies Work[]) {
        assert.deepEqual(await api.submit({ ...submission, work }), refused(422), JSON.stringify(work));
    }
});

test("runs are judged one at a time, newest first in the history", async () => {
    let running = 0;
    let most = 0;
    const created = await signedIn({
        run: async () => {
            most = Math.max(most, ++running);
            await new Promise((resolve) => setTimeout(resolve, 1));
            running--;
            return { kind: "exited", success: true, stdout: "3\n" } as const;
        },
    });
    const first = value(await created.api.submit(submission)).id;
    const second = value(await created.api.submit(submission)).id;
    const { done } = follow(created);
    assert.deepEqual(
        value(await created.api.history(SPACE, "sum", "sum")).map((run) => run.id),
        [second, first],
    );
    await done;
    await new Promise((resolve) => setTimeout(resolve, 10));
    assert.equal(most, 1);
});

test("a run cut off by a reload shows as failed, not as waiting forever", async () => {
    const storage = memoryStorage();
    const before = await signedIn({ storage, run: () => new Promise(() => {}) });
    const { id } = value(await before.api.submit(submission));

    const after = server({ storage });
    assert.equal(value(await after.api.history(SPACE, "sum", "sum"))[0].state, "failed");
    assert.equal(value(await after.api.progress(id)).state, "failed");
});

test("a closed stream hears nothing more", async () => {
    const created = await signedIn();
    const seen: unknown[] = [];
    created.followRuns({ ...ignore, onRun: (run) => seen.push(run), onCase: (result) => seen.push(result) }).close();
    const { done } = follow(created);
    await created.api.submit(submission);
    await done;
    assert.deepEqual(seen, []);
});

test("keeps a bounded history", async () => {
    const created = await signedIn();
    const { done } = follow(created);
    for (let index = 0; index < 60; index++) await created.api.submit(submission);
    await done;
    assert.equal(value(await created.api.history(SPACE, "sum", "sum")).length, 50);
});

test("a stored value that is not JSON reads as absent", async () => {
    const storage = memoryStorage();
    storage.setItem("pals-demo:session", "not json");
    assert.deepEqual(await server({ storage }).api.catalog(SPACE), refused(401));
});
