import type { Grade } from "@pals/contracts/Grade";
import type { InvitationStatus } from "@pals/contracts/InvitationStatus";
import type { ResultRow } from "@pals/contracts/ResultRow";
import assert from "node:assert/strict";
import { test } from "node:test";
import { changedRows, person, reorder, sortGrades, type Order } from "./results.ts";

const graded = (grade: number): Grade => ({ status: "graded", grade });
const row = (subject: string, group: string | null, grade: Grade, name: string | null = null, provider = "ets"): ResultRow => ({
    kind: "member",
    provider,
    subject,
    name,
    email: null,
    group,
    ...grade,
});
const invited = (email: string, status: InvitationStatus = "not-joined"): ResultRow => ({ kind: "invited", provider: "vhome", email, status });
const people = (rows: readonly ResultRow[], order: Order) => sortGrades(rows, order, "fr").map(person);

const rows = [
    row("etudiant10", "g02", graded(50)),
    row("etudiant2", null, { status: "absent" }),
    row("etudiant1", "g10", graded(100)),
    row("etudiant3", "g02", { status: "pending" }),
];

test("a member reads as their name, else their subject, and an invitation as its email", () => {
    assert.equal(person(row("etudiant1", null, graded(1), "Céline Dion")), "Céline Dion");
    assert.equal(person(row("etudiant1", null, graded(1))), "etudiant1");
    assert.equal(person(invited("new@pals.ca")), "new@pals.ca");
});

test("people sort as a reader counts them", () => {
    assert.deepEqual(people(rows, { column: "account", direction: "ascending" }), ["etudiant1", "etudiant2", "etudiant3", "etudiant10"]);
    assert.deepEqual(people(rows, { column: "account", direction: "descending" }), ["etudiant10", "etudiant3", "etudiant2", "etudiant1"]);
});

test("equal groups sort by person, and no group comes last both ways", () => {
    assert.deepEqual(people(rows, { column: "group", direction: "ascending" }), ["etudiant3", "etudiant10", "etudiant1", "etudiant2"]);
    assert.deepEqual(people(rows, { column: "group", direction: "descending" }), ["etudiant1", "etudiant3", "etudiant10", "etudiant2"]);
});

test("grades sort by value, and a student without one comes last both ways", () => {
    assert.deepEqual(people(rows, { column: "grade", direction: "ascending" }), ["etudiant10", "etudiant1", "etudiant3", "etudiant2"]);
    assert.deepEqual(people(rows, { column: "grade", direction: "descending" }), ["etudiant1", "etudiant10", "etudiant3", "etudiant2"]);
});

test("invitations come after every student, a conflict last", () => {
    const all = [invited("b@pals.ca", "conflict"), invited("a@pals.ca"), ...rows];
    assert.deepEqual(people(all, { column: "grade", direction: "ascending" }).slice(-2), ["a@pals.ca", "b@pals.ca"]);
    assert.deepEqual(people(all, { column: "group", direction: "ascending" }).slice(-3), ["etudiant2", "a@pals.ca", "b@pals.ca"]);
});

test("a grade status the API added after this page sorts last", () => {
    const newer = row("etudiant0", null, { status: "excused" } as unknown as Grade);
    assert.equal(people([newer, ...rows], { column: "grade", direction: "ascending" }).at(-1), "etudiant0");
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

test("the same subject at two providers is two people", () => {
    const before = [row("a", null, graded(50))];
    assert.equal(changedRows(before, [row("a", null, graded(50), null, "vhome")]), 2);
});

test("an invitation that resolves is one row gone and one new", () => {
    assert.equal(changedRows([invited("a@pals.ca")], [invited("a@pals.ca", "conflict")]), 1);
    assert.equal(changedRows([invited("a@pals.ca")], [row("a", null, { status: "absent" })]), 2);
});
