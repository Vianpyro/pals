import type { CaseResult } from "@pals/contracts/CaseResult";
import type { RunStatus } from "@pals/contracts/RunStatus";
import assert from "node:assert/strict";
import { test } from "node:test";
import { caseLook, isPeak, runLook } from "./badges.ts";

test("each verdict has an icon of its own within its family", () => {
    assert.deepEqual(caseLook("passed"), { family: "success", icon: "check" });
    assert.deepEqual(caseLook("wrong-answer"), { family: "danger", icon: "x" });
    assert.deepEqual(caseLook("wrong-format"), { family: "danger", icon: "x" });
    assert.deepEqual(caseLook("crashed"), { family: "danger", icon: "zap" });
    assert.deepEqual(caseLook("timed-out"), { family: "warning", icon: "clock" });
});

test("a judge's failure is not shown as the student's", () => {
    assert.equal(runLook({ state: "failed" }).family, "warning");
    assert.equal(runLook({ state: "done", passed: false }).family, "danger");
});

test("a value the API added after this page is shown as a warning", () => {
    assert.equal(caseLook("memory-exceeded" as unknown as CaseResult["verdict"]).family, "warning");
    assert.equal(runLook({ state: "cancelled" } as unknown as RunStatus).family, "warning");
});

test("only a full check that passes is a peak, hidden tests included", () => {
    const run = { id: "1", enqueued_at: "2026-01-01T00:00:00Z" };
    assert.ok(isPeak({ ...run, kind: "check", state: "done", passed: true }));
    assert.ok(!isPeak({ ...run, kind: "precheck", state: "done", passed: true }));
    assert.ok(!isPeak({ ...run, kind: "check", state: "done", passed: false }));
    assert.ok(!isPeak({ ...run, kind: "check", state: "running" }));
});
