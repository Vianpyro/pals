import type { Access } from "@pals/contracts/Access";
import assert from "node:assert/strict";
import { test } from "node:test";
import type { Translate } from "./i18n.ts";
import { availability, buildText, caseText, failureText, gradeText, isTransient, runLabel, runText, saveText, signInFailure } from "./messages.ts";

const t: Translate = (key, values) => (values ? `${key} ${JSON.stringify(values)}` : key);

test("a known status has its own message", () => {
    assert.equal(failureText(t, { kind: "status", status: 404 }, { 404: "catalog.unknownCourse" }), "catalog.unknownCourse");
});

test("an API restarting behind nginx says so, wherever it happens", () => {
    assert.equal(failureText(t, { kind: "status", status: 502 }), "server.starting");
});

test("another status is shown by its number", () => {
    assert.equal(failureText(t, { kind: "status", status: 500 }), 'server.error {"status":500}');
});

test("no answer at all is the server out of reach", () => {
    assert.equal(failureText(t, { kind: "unreachable" }), "server.unreachable");
});

test("a judged run says whether it passed", () => {
    assert.equal(runText(t, { state: "done", passed: true }), "run.passed");
    assert.equal(runText(t, { state: "done", passed: false }), "run.notPassed");
    assert.equal(runLabel(t, { state: "done", passed: true }), "run.label.passed");
    assert.equal(runLabel(t, { state: "done", passed: false }), "run.label.notPassed");
});

test("a run whose code was not built does not blame the tests", () => {
    const failed = { state: "done", passed: false } as const;
    assert.equal(runText(t, failed, { run: "r", outcome: "failed", diagnostics: "", truncated: false }), "run.notBuilt");
    assert.equal(runText(t, failed, { run: "r", outcome: "timed-out" }), "run.notBuilt");
    assert.equal(runText(t, failed, { run: "r", outcome: "built", diagnostics: "", truncated: false }), "run.notPassed");
});

test("a state the API added after this page shows the fallback text", () => {
    const newer = { state: "cancelled" } as unknown as Parameters<typeof runText>[1];
    assert.equal(runText(t, newer), "run.unknown");
    assert.equal(runLabel(t, newer), "run.label.unknown");
});

test("each case verdict has its own text", () => {
    assert.equal(caseText(t, "passed"), "case.passed");
    assert.equal(caseText(t, "wrong-answer"), "case.wrongAnswer");
    assert.equal(caseText(t, "wrong-format"), "case.wrongFormat");
    assert.equal(caseText(t, "failed"), "case.failed");
    assert.equal(caseText(t, "crashed"), "case.crashed");
    assert.equal(caseText(t, "timed-out"), "case.timedOut");
});

test("a case verdict the API added after this page shows the fallback text", () => {
    const newer = "memory-exceeded" as unknown as Parameters<typeof caseText>[1];
    assert.equal(caseText(t, newer), "case.unknown");
});

test("each build outcome has its own text", () => {
    assert.equal(buildText(t, "built"), "build.built");
    assert.equal(buildText(t, "failed"), "build.failed");
    assert.equal(buildText(t, "timed-out"), "build.timedOut");
});

test("a build outcome the API added after this page shows the fallback text", () => {
    const newer = "out-of-memory" as unknown as Parameters<typeof buildText>[1];
    assert.equal(buildText(t, newer), "build.unknown");
});

test("a draft is saved, being saved, or not saved whatever the reason", () => {
    assert.equal(saveText(t, { kind: "blank" }), "");
    assert.equal(saveText(t, { kind: "saved" }), "draft.saved");
    assert.equal(saveText(t, { kind: "pending" }), "draft.saving");
    assert.equal(saveText(t, { kind: "failed", failure: { kind: "unreachable" } }), "draft.notSaved");
    assert.equal(saveText(t, { kind: "conflict", current: { revision: 2, work: null } }), "draft.notSaved");
});

const at = "2026-01-01T09:00:00Z";
const now = new Date("2026-01-01T08:00:00Z");

const before = "2025-01-01T00:00:00Z";

const entry = (access: Access | null, open: boolean, opens_at: string | null, closes_at: string | null) => ({
    id: "sum",
    title: "Somme",
    open,
    access,
    opens_at,
    closes_at,
});

test("an open activity knows when it closes, if it ever does", () => {
    assert.deepEqual(availability(entry("write", true, null, at), now), { kind: "open", until: new Date(at) });
    assert.deepEqual(availability(entry("write", true, null, null), now), { kind: "open", until: null });
});

test("an activity left open after its close tells no end", () => {
    assert.deepEqual(availability(entry("write", false, before, before), now), { kind: "open", until: null });
});

test("a closed activity may still be read", () => {
    assert.deepEqual(availability(entry("read", false, before, before), now), { kind: "readOnly" });
});

test("a locked activity is upcoming, closed, or not scheduled", () => {
    assert.deepEqual(availability(entry(null, false, at, null), now), { kind: "upcoming", opens: new Date(at) });
    assert.deepEqual(availability(entry(null, false, before, null), now), { kind: "closed" });
    assert.deepEqual(availability(entry(null, false, null, null), now), { kind: "unscheduled" });
});

test("only an absent answer or a server fault may pass on its own", () => {
    assert.ok(isTransient({ kind: "unreachable" }));
    assert.ok(isTransient({ kind: "status", status: 502 }));
    assert.ok(!isTransient({ kind: "status", status: 403 }));
});

test("a graded student shows the grade, the others their status", () => {
    const row = { kind: "member", provider: "ets", subject: "etudiant1", name: null, email: null, group: null } as const;
    assert.equal(gradeText(t, { ...row, status: "graded", grade: 75 }), 'results.graded {"grade":75}');
    assert.equal(gradeText(t, { ...row, status: "absent" }), "results.absent");
    assert.equal(gradeText(t, { ...row, status: "pending" }), "results.pending");
    assert.equal(gradeText(t, { ...row, status: "ungraded" }), "results.ungraded");
});

test("an invitation shows whether it waits or conflicts", () => {
    const invited = { kind: "invited", provider: "vhome", email: "new@pals.ca" } as const;
    assert.equal(gradeText(t, { ...invited, status: "not-joined" }), "results.notJoined");
    assert.equal(gradeText(t, { ...invited, status: "conflict" }), "results.conflict");
});

test("a grade status the API added after this page shows the fallback text", () => {
    const newer = { kind: "member", provider: "ets", subject: "etudiant1", name: null, email: null, group: null, status: "excused" } as unknown as Parameters<typeof gradeText>[1];
    assert.equal(gradeText(t, newer), "results.unknown");
});

test("an OpenID sign-in that came back refused says so", () => {
    assert.equal(signInFailure("?space=log200-a26&sign-in=refused"), "signIn.providerRefused");
});

test("a person no roster names is told so", () => {
    assert.equal(signInFailure("?sign-in=not-enrolled"), "signIn.notEnrolled");
});

test("an unknown sign-in reason says nothing", () => {
    assert.equal(signInFailure("?sign-in=toString"), undefined);
    assert.equal(signInFailure("?space=log200-a26"), undefined);
});
