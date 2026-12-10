import type { BuildResult } from "@log791/contracts/BuildResult";
import type { CaseResult } from "@log791/contracts/CaseResult";
import type { RunStatus } from "@log791/contracts/RunStatus";
import assert from "node:assert/strict";
import { test } from "node:test";
import { firstFailure, pipeline, visibleCount } from "./pipeline.ts";

const built: BuildResult = { run: "1", outcome: "built", diagnostics: "", truncated: false };
const broken: BuildResult = { run: "1", outcome: "failed", diagnostics: "error", truncated: false };
const output = (position: number, verdict: "passed" | "wrong-answer"): CaseResult => ({ run: "1", position, kind: "output", verdict, actual: "", truncated: false });
const steps = (status: RunStatus, build?: BuildResult, results: CaseResult[] = []) =>
    pipeline(status, build, results).map(({ name, state }) => `${name} ${state}`);

test("a waiting run has everything ahead of it", () => {
    assert.deepEqual(steps({ state: "waiting" }), ["queue active", "tests todo", "verdict todo"]);
});

test("a running run shows its tests under way, and its build once reported", () => {
    assert.deepEqual(steps({ state: "running" }), ["queue passed", "tests active", "verdict todo"]);
    assert.deepEqual(steps({ state: "running" }, built), ["queue passed", "build passed", "tests active", "verdict todo"]);
});

test("a failed build stops the tests", () => {
    assert.deepEqual(steps({ state: "running" }, broken), ["queue passed", "build failed", "tests stopped", "verdict todo"]);
    assert.deepEqual(steps({ state: "done", passed: false }, broken), ["queue passed", "build failed", "tests stopped", "verdict failed"]);
});

test("visible tests that pass do not make the verdict pass", () => {
    assert.deepEqual(steps({ state: "done", passed: false }, undefined, [output(0, "passed")]), ["queue passed", "tests passed", "verdict failed"]);
    assert.deepEqual(steps({ state: "done", passed: false }, undefined, [output(0, "passed"), output(1, "wrong-answer")]), [
        "queue passed",
        "tests failed",
        "verdict failed",
    ]);
});

test("a judged run that reported no visible test shows no such step", () => {
    assert.deepEqual(steps({ state: "done", passed: true }), ["queue passed", "verdict passed"]);
});

test("a run replaced or that the judge could not finish has no verdict", () => {
    assert.deepEqual(steps({ state: "replaced" }), ["queue stopped"]);
    assert.deepEqual(steps({ state: "failed" }, undefined, [output(0, "passed")]), ["queue passed", "tests stopped", "verdict stopped"]);
});

test("a state the API added after this page shows no step", () => {
    assert.deepEqual(steps({ state: "cancelled" } as unknown as RunStatus), []);
});

test("visible tests are counted out of the published ones, or of those reported once judged", () => {
    const results = [output(0, "passed"), output(1, "wrong-answer")];
    assert.deepEqual(visibleCount({ state: "running" }, results, 3), { passed: 1, total: 3 });
    assert.equal(visibleCount({ state: "running" }, results, 0), null);
    assert.deepEqual(visibleCount({ state: "done", passed: false }, results, 0), { passed: 1, total: 2 });
    assert.equal(visibleCount({ state: "done", passed: true }, [], 0), null);
});

test("the first test that does not pass is the one to look at, else the first", () => {
    assert.equal(firstFailure([output(0, "passed"), output(1, "wrong-answer"), output(2, "wrong-answer")]), 1);
    assert.equal(firstFailure([output(0, "passed"), output(1, "passed")]), 0);
});
