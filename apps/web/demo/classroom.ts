// A made-up class, for the staff's side of the demo: who may sign in, and a closed quiz with its grades.
import type { Capability } from "@pals/contracts/Capability";
import type { Grade } from "@pals/contracts/Grade";
import type { StudentGrade } from "@pals/contracts/StudentGrade";

/** A row of the made-up class: a member, as the API sends one */
export type Student = { kind: "member" } & StudentGrade;

// Lowest rank first, each with what it adds to the one below, as an offering starts (apps/api/src/spaces.rs)
const PRESETS = [
    { role: "student", adds: ["run"] },
    { role: "ta", adds: ["view_results"] },
    {
        role: "instructor",
        adds: [
            "view_private_content",
            "view_accommodations",
            "manage_accommodations",
            "manage_schedules",
            "manage_sources",
            "manage_members",
            "rejudge",
        ],
    },
    { role: "coordinator", adds: ["manage_roles", "all_groups"] },
] as const satisfies readonly { role: string; adds: readonly Capability[] }[];

export type Role = (typeof PRESETS)[number]["role"];
type Account = { role: Role; group: string | null };

export const capabilitiesOf = (role: Role): Capability[] =>
    PRESETS.slice(0, PRESETS.findIndex((preset) => preset.role === role) + 1).flatMap(({ adds }): readonly Capability[] => adds);

/** One per role, named on the page (vite.demo.config.js) */
export const ACCOUNTS: ReadonlyMap<string, Account> = new Map([
    ["etudiant1", { role: "student", group: "g01" }],
    ["auxiliaire1", { role: "ta", group: "g01" }],
    ["enseignant1", { role: "instructor", group: "g02" }],
    ["coordonnateur1", { role: "coordinator", group: null }],
]);

/** Any other name signs in as a student */
export const accountOf = (id: string): Account => ACCOUNTS.get(id) ?? { role: "student", group: null };

export type Quiz = {
    id: string;
    title: string;
    /** Every student's grade, `elapsed` ms after the results were first read */
    grades(elapsed: number): Student[];
};

/** How often the made-up judge ends one of the finals still waiting */
export const JUDGED_EVERY_MS = 7000;

const GROUPS = ["g01", "g02", "g03"];
// Four exercises worth 25 each; null did not sit it. Dealt to the groups in turn.
const FINALS = [
    75, 100, 50, 100, 75, null, 25, 100, 75, 100, 50, 75, 0, 75, 100, 100, null, 50, 75, 100, 25, 50, 75, 100, 100, 75, 50, 75, 100, 100, 25, 75, null, 100, 50, 75,
];
// Their finals end last, one per group in turn
const LATE = [3, 4, 2, 9, 13, 11];

function gradeOf(index: number, judged: number): Grade {
    const late = LATE.indexOf(index);
    if (late >= judged) return { status: "pending" };
    const grade = FINALS[index];
    return grade === null ? { status: "absent" } : { status: "graded", grade };
}

export const quiz: Quiz = {
    id: "quiz-1",
    title: "Quiz 1",
    grades(elapsed) {
        const judged = Math.floor(elapsed / JUDGED_EVERY_MS);
        return FINALS.map((_, index) => ({
            kind: "member",
            provider: "demo",
            subject: `etudiant${index + 1}`,
            name: null,
            email: null,
            group: GROUPS[index % GROUPS.length],
            ...gradeOf(index, judged),
        }));
    },
};
