// The staff's table of grades: how it sorts, and what changed between two reads.
import type { StudentGrade } from "@log791/contracts/StudentGrade";

export type Column = "account" | "group" | "grade";
export type Order = { column: Column; direction: "ascending" | "descending" };

/** The order a click on a column's header asks for */
export const reorder = (order: Order, column: Column): Order => ({
    column,
    direction: order.column === column && order.direction === "ascending" ? "descending" : "ascending",
});

// Below the grades, in this order; a status added to the API after this page comes after them
const STATUSES: readonly StudentGrade["status"][] = ["graded", "pending", "absent", "ungraded"];
const rank = ({ status }: StudentGrade) => (STATUSES.includes(status) ? STATUSES.indexOf(status) : STATUSES.length);

/** A sorted copy. A row with nothing to sort by stays last in both directions, and ties sort by account. */
export function sortGrades(rows: readonly StudentGrade[], { column, direction }: Order, language: string): StudentGrade[] {
    // etudiant2 before etudiant10
    const { compare } = new Intl.Collator(language, { numeric: true });
    const turn = direction === "ascending" ? 1 : -1;
    const by: Record<Column, (a: StudentGrade, b: StudentGrade) => number> = {
        account: (a, b) => turn * compare(a.account, b.account),
        group: (a, b) =>
            a.group === null || b.group === null ? Number(a.group === null) - Number(b.group === null) : turn * compare(a.group, b.group),
        grade: (a, b) => (a.status === "graded" && b.status === "graded" ? turn * (a.grade - b.grade) : rank(a) - rank(b)),
    };
    return [...rows].sort((a, b) => by[column](a, b) || compare(a.account, b.account));
}

/** All a row tells besides its account, as one value to compare */
export const rowValue = (row: StudentGrade) => [row.group, row.status, row.status === "graded" ? row.grade : ""].join(" ");

/** How many rows are new, gone, or tell something else than before */
export function changedRows(before: readonly StudentGrade[], after: readonly StudentGrade[]): number {
    const left = new Map(before.map((row) => [row.account, rowValue(row)]));
    let changed = 0;
    for (const row of after) {
        if (left.get(row.account) !== rowValue(row)) changed++;
        left.delete(row.account);
    }
    return changed + left.size;
}
