// The staff's table of grades: how it sorts, and what changed between two reads.
import type { ResultRow } from "@pals/contracts/ResultRow";

export type Column = "account" | "group" | "grade";
export type Order = { column: Column; direction: "ascending" | "descending" };

/** The order a click on a column's header asks for */
export const reorder = (order: Order, column: Column): Order => ({
    column,
    direction: order.column === column && order.direction === "ascending" ? "descending" : "ascending",
});

/** How the table names someone: a member by their name, else their subject; an invitation by its email */
export const person = (row: ResultRow) => (row.kind === "member" ? (row.name ?? row.subject) : row.email);

/** Who the row is about, unique across providers and kinds */
export const rowKey = (row: ResultRow) => (row.kind === "member" ? `member:${row.provider}:${row.subject}` : `invited:${row.provider}:${row.email}`);

/** An invitation has no account, so no group */
export const groupOf = (row: ResultRow) => (row.kind === "member" ? row.group : null);

// Below the grades, in this order; a status added to the API after this page comes after them
const STATUSES: readonly ResultRow["status"][] = ["graded", "pending", "absent", "ungraded", "not-joined", "conflict"];
const rank = ({ status }: ResultRow) => (STATUSES.includes(status) ? STATUSES.indexOf(status) : STATUSES.length);

/** A sorted copy. A row with nothing to sort by stays last in both directions, and ties sort by person. */
export function sortGrades(rows: readonly ResultRow[], { column, direction }: Order, language: string): ResultRow[] {
    // etudiant2 before etudiant10
    const { compare } = new Intl.Collator(language, { numeric: true });
    const turn = direction === "ascending" ? 1 : -1;
    const by: Record<Column, (a: ResultRow, b: ResultRow) => number> = {
        account: (a, b) => turn * compare(person(a), person(b)),
        group: (a, b) => {
            const [left, right] = [groupOf(a), groupOf(b)];
            return left === null || right === null ? Number(left === null) - Number(right === null) || rank(a) - rank(b) : turn * compare(left, right);
        },
        grade: (a, b) =>
            a.kind === "member" && b.kind === "member" && a.status === "graded" && b.status === "graded" ? turn * (a.grade - b.grade) : rank(a) - rank(b),
    };
    return [...rows].sort((a, b) => by[column](a, b) || compare(person(a), person(b)));
}

/** All a row tells besides who it is about, as one value to compare */
export const rowValue = (row: ResultRow) =>
    [person(row), groupOf(row), row.status, row.kind === "member" && row.status === "graded" ? row.grade : ""].join(" ");

/** How many rows are new, gone, or tell something else than before */
export function changedRows(before: readonly ResultRow[], after: readonly ResultRow[]): number {
    const left = new Map(before.map((row) => [rowKey(row), rowValue(row)]));
    let changed = 0;
    for (const row of after) {
        if (left.get(rowKey(row)) !== rowValue(row)) changed++;
        left.delete(rowKey(row));
    }
    return changed + left.size;
}
