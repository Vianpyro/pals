import type { Work } from "@log791/contracts/Work";
import assert from "node:assert/strict";
import { afterEach, test } from "node:test";
import { capabilities, catalog, chooseTheme, exercises, preferences, progress, results, resultsFile, saveDraft, signOut, submit } from "./api.ts";

const code = (source: string): Work => ({ type: "code", language_pack: "python", files: [{ path: "main.py", source }] });

type Sent = { url: string; method: string; headers: Headers; body: string | null };

const realFetch = globalThis.fetch;
afterEach(() => {
    globalThis.fetch = realFetch;
});

// The API answers `response`, or fetch rejects as when the network is down; returns what was sent
function serve(response: Response | "unreachable"): Sent[] {
    const sent: Sent[] = [];
    globalThis.fetch = async (input, init) => {
        sent.push({
            url: String(input),
            method: init?.method ?? "GET",
            headers: new Headers(init?.headers),
            body: typeof init?.body === "string" ? init.body : null,
        });
        if (response === "unreachable") throw new TypeError("Failed to fetch");
        return response;
    };
    return sent;
}

test("reads a space's catalog, its identifier kept inside one path segment", async () => {
    const entries = [{ id: "sum", title: "Somme", open: true, opens_at: null, closes_at: null }];
    const sent = serve(Response.json(entries));
    assert.deepEqual(await catalog("log/200"), { ok: true, value: entries });
    assert.equal(sent[0].url, "/api/spaces/log%2F200/activities");
});

test("reads the exercises drawn in an activity, each identifier inside one path segment", async () => {
    const sent = serve(Response.json(["sum"]));
    assert.deepEqual(await exercises("log200", "a/b"), { ok: true, value: ["sum"] });
    assert.equal(sent[0].url, "/api/spaces/log200/activities/a%2Fb");
});

test("reads what the session may do in a space", async () => {
    const sent = serve(Response.json(["run", "view_results"]));
    assert.deepEqual(await capabilities("log/200"), { ok: true, value: ["run", "view_results"] });
    assert.equal(sent[0].url, "/api/spaces/log%2F200/capabilities");
});

test("reads an activity's grades, and links to the same as a file", async () => {
    const grades = [{ account: "etudiant1", group: "g01", status: "graded", grade: 75 }];
    const sent = serve(Response.json(grades));
    assert.deepEqual(await results("log200", "a/b"), { ok: true, value: grades });
    assert.equal(sent[0].url, "/api/spaces/log200/activities/a%2Fb/results");
    assert.equal(resultsFile("log200", "a/b"), "/api/spaces/log200/activities/a%2Fb/results.csv");
});

test("an error status is a failure carrying it", async () => {
    serve(new Response(null, { status: 401 }));
    assert.deepEqual(await progress("0193"), { ok: false, failure: { kind: "status", status: 401 } });
});

test("a server out of reach is a failure, not an exception", async () => {
    serve("unreachable");
    assert.deepEqual(await catalog("log200"), { ok: false, failure: { kind: "unreachable" } });
});

test("a submission is posted as JSON and answers the new run's id", async () => {
    const sent = serve(Response.json({ id: "0193" }, { status: 202 }));
    const submission = { space: "log200", activity: "weekly", exercise: "sum", work: code("print(1)") };
    assert.deepEqual(await submit(submission), { ok: true, value: { id: "0193" } });
    assert.equal(sent[0].method, "POST");
    assert.equal(sent[0].headers.get("Content-Type"), "application/json");
    assert.deepEqual(JSON.parse(sent[0].body ?? ""), submission);
});

test("signing out reads no body", async () => {
    serve(new Response(null, { status: 204 }));
    assert.deepEqual(await signOut(), { ok: true, value: undefined });
});

test("reads the account's preferences", async () => {
    const sent = serve(Response.json({ theme: "dark" }));
    assert.deepEqual(await preferences(), { ok: true, value: { theme: "dark" } });
    assert.equal(sent[0].url, "/api/preferences");
});

test("a theme is put as a JSON string and answers nothing", async () => {
    const sent = serve(new Response(null, { status: 204 }));
    assert.deepEqual(await chooseTheme("light"), { ok: true, value: undefined });
    assert.equal(sent[0].method, "PUT");
    assert.equal(sent[0].url, "/api/preferences/theme");
    assert.equal(sent[0].body, "\"light\"");
});

test("a draft is put as JSON on its exercise and answers the revision it became", async () => {
    const sent = serve(Response.json({ revision: 4 }));
    assert.deepEqual(await saveDraft("log200", "weekly", "sum", { base: 3, work: code("print(1)") }), {
        ok: true,
        value: { kind: "saved", revision: 4 },
    });
    assert.equal(sent[0].method, "PUT");
    assert.equal(sent[0].url, "/api/spaces/log200/activities/weekly/exercises/sum/draft");
    assert.deepEqual(JSON.parse(sent[0].body ?? ""), { base: 3, work: code("print(1)") });
});

test("a draft written on a stale revision answers the current one, not a failure", async () => {
    serve(Response.json({ revision: 5, work: code("print(2)") }, { status: 409 }));
    assert.deepEqual(await saveDraft("log200", "weekly", "sum", { base: 3, work: code("print(1)") }), {
        ok: true,
        value: { kind: "conflict", current: { revision: 5, work: code("print(2)") } },
    });
});

test("a 409 elsewhere stays a failure", async () => {
    serve(new Response(null, { status: 409 }));
    assert.deepEqual(await progress("0193"), { ok: false, failure: { kind: "status", status: 409 } });
});
