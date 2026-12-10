import type { Grade } from "@log791/contracts/Grade";
import type { StudentGrade } from "@log791/contracts/StudentGrade";
import assert from "node:assert/strict";
import { test } from "node:test";
import { changedRows, reorder, sortGrades, type Order } from "./results.ts";

const graded = (grade: number): Grade => ({ status: "graded", grade });
const row = (account: string, group: string | null, grade: Grade): StudentGrade => ({ account, group, ...grade });
const accounts = (rows: readonly StudentGrade[], order: Order) => sortGrades(rows, order, "fr").map(({ account }) => account);

const rows = [
    row("etudiant10", "g02", graded(50)),
    row("etudiant2", null, { status: "absent" }),
    row("etudiant1", "g10", graded(100)),
    row("etudiant3", "g02", { status: "pending" }),
];

test("accounts sort as a reader counts them", () => {
    assert.deepEqual(accounts(rows, { column: "account", direction: "ascending" }), ["etudiant1", "etudiant2", "etudiant3", "etudiant10"]);
    assert.deepEqual(accounts(rows, { column: "account", direction: "descending" }), ["etudiant10", "etudiant3", "etudiant2", "etudiant1"]);
});

test("equal groups sort by account, and no group comes last both ways", () => {
    assert.deepEqual(accounts(rows, { column: "group", direction: "ascending" }), ["etudiant3", "etudiant10", "etudiant1", "etudiant2"]);
    assert.deepEqual(accounts(rows, { column: "group", direction: "descending" }), ["etudiant1", "etudiant3", "etudiant10", "etudiant2"]);
});

test("grades sort by value, and a student without one comes last both ways", () => {
    assert.deepEqual(accounts(rows, { column: "grade", direction: "ascending" }), ["etudiant10", "etudiant1", "etudiant3", "etudiant2"]);
    assert.deepEqual(accounts(rows, { column: "grade", direction: "descending" }), ["etudiant1", "etudiant10", "etudiant3", "etudiant2"]);
});

test("a grade status the API added after this page sorts last", () => {
    const newer = row("etudiant0", null, { status: "excused" } as unknown as Grade);
    assert.equal(accounts([newer, ...rows], { column: "grade", direction: "ascending" }).at(-1), "etudiant0");
});

test("sorting leaves the rows it was given in place", () => {
    const given = [...rows];
    sortGrades(rows, { column: "account", direction: "ascending" }, "fr");
    assert.deepEqual(rows, given);
});

test("a new column starts ascending, the same one turns around", () => {
    const first = reorder({ column: "account", direction: "descending" }, "grade");
    assert.deepEqual(first, { column: "grade", direction: "ascending" });
    assert.deepEqual(reorder(first, "grade"), { column: "grade", direction: "descending" });
    assert.deepEqual(reorder(reorder(first, "grade"), "grade"), first);
});

test("a row counts as changed when it is new, gone, or tells something else", () => {
    const before = [row("a", "g01", { status: "pending" }), row("b", "g01", graded(50)), row("c", null, graded(50))];
    assert.equal(changedRows(before, before.map((same) => ({ ...same }))), 0);
    assert.equal(changedRows(before, [row("a", "g01", graded(75)), ...before.slice(1)]), 1);
    assert.equal(changedRows(before, [before[0], before[1], row("c", "g02", graded(50))]), 1);
    assert.equal(changedRows(before, [before[0], before[1], row("d", null, graded(50))]), 2);
});
