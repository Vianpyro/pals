import assert from "node:assert/strict";
import { test } from "node:test";
import { ACCOUNTS, capabilitiesOf, JUDGED_EVERY_MS, quiz } from "./classroom.ts";

const pending = (elapsed: number) => quiz.grades(elapsed).filter(({ status }) => status === "pending").length;

test("each role adds to the one below it", () => {
    assert.deepEqual(capabilitiesOf("student"), ["run"]);
    assert.deepEqual(capabilitiesOf("ta"), ["run", "view_results"]);
    assert.ok(capabilitiesOf("instructor").includes("manage_schedules"));
    assert.ok(!capabilitiesOf("instructor").includes("all_groups"));
    assert.ok(capabilitiesOf("coordinator").includes("all_groups"));
});

test("there is one account per role, each group's staff with students to read", () => {
    assert.deepEqual([...ACCOUNTS.values()].map(({ role }) => role), ["student", "ta", "instructor", "coordinator"]);
    const groups = new Set(quiz.grades(0).map(({ group }) => group));
    for (const { role, group } of ACCOUNTS.values()) if (role === "ta" || role === "instructor") assert.ok(groups.has(group));
});

test("the judge grades the quiz's last finals one at a time, then none is left", () => {
    const start = pending(0);
    assert.ok(start > 0);
    assert.equal(pending(JUDGED_EVERY_MS - 1), start);
    assert.equal(pending(JUDGED_EVERY_MS), start - 1);
    assert.equal(pending(JUDGED_EVERY_MS * start), 0);
    assert.equal(quiz.grades(0).length, quiz.grades(JUDGED_EVERY_MS * start).length);
});

test("a class shows every status a closed activity can have, and grades within bounds", () => {
    const rows = quiz.grades(0);
    assert.deepEqual([...new Set(rows.map(({ status }) => status))].sort(), ["absent", "graded", "pending"]);
    assert.ok(rows.every((row) => row.status !== "graded" || (row.grade >= 0 && row.grade <= 100)));
    assert.equal(new Set(rows.map(({ account }) => account)).size, rows.length);
});
