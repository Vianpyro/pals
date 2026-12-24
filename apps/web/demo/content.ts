// The demo's exercises, read from examples/content at build time (instance.ts).
// Hidden cases included, because the examples are public. Real course content must never come through here.
import { parse } from "smol-toml";
import type { Case, Compare } from "./judging.ts";

type TitledCase = Case & { title: string | null };
export type Exercise = { id: string; title: string; statement: string; cases: TitledCase[]; compare: Compare };

const STATEMENT = /^(.*\/exercises\/([^/]+))\/statement\.md$/;

// packages/content validates the examples in full, so the demo only reads them
type CaseList = { case: { name: string; title?: string; generate?: object }[] };

function readCases(files: Record<string, string>, exercise: string, kind: "visible" | "hidden"): TitledCase[] {
    const dir = `${exercise}/assessment/${kind}`;
    const list = files[`${dir}/cases.toml`];
    if (list === undefined) return [];
    const read = (file: string) => {
        const contents = files[`${dir}/${file}`];
        if (contents === undefined) throw new Error(`Missing file: ${dir}/${file}`);
        return contents;
    };
    // shortcut: a generated case is left out, until the demo runs the generators
    const written = (parse(list) as CaseList).case.filter(({ generate }) => generate === undefined);
    return written.map(({ name, title = null }) => ({
        title,
        input: read(`${name}.in`),
        expected: read(`${name}.out`),
        visible: kind === "visible",
    }));
}

/** `files` maps paths to contents. Markdown statements only, since Typst and LaTeX need the publisher. */
export function readExercises(files: Record<string, string>): Exercise[] {
    const exercises: Exercise[] = [];
    for (const [path, statement] of Object.entries(files)) {
        const [, exercise, id] = STATEMENT.exec(path) ?? [];
        if (!exercise || !id) continue;
        const manifest = files[`${exercise}/exercise.toml`];
        if (manifest === undefined) throw new Error(`Missing file: ${exercise}/exercise.toml`);
        const { title, code } = parse(manifest) as { title: string; code?: { compare?: Compare } };
        // In run order, as packages/content gives them to the judge
        const cases = [...readCases(files, exercise, "visible"), ...readCases(files, exercise, "hidden")];
        exercises.push({ id, title, statement, cases, compare: code?.compare ?? "lines" });
    }
    return exercises.sort((a, b) => a.id.localeCompare(b.id));
}

export type Activity = { id: string; title: string; exercises: string[] };

const ACTIVITY = /\/activities\/([^/]+)\.toml$/;
type ActivityFile = { title: string; slots: { pool: string[] }[] };

export function readActivities(files: Record<string, string>): Activity[] {
    const activities: Activity[] = [];
    for (const [path, text] of Object.entries(files)) {
        const [, id] = ACTIVITY.exec(path) ?? [];
        if (!id) continue;
        const { title, slots } = parse(text) as ActivityFile;
        // shortcut: each slot's first exercise stands for the seat's draw (packages/content), until the demo has seats
        activities.push({ id, title, exercises: slots.map(({ pool: [first] }) => first) });
    }
    return activities.sort((a, b) => a.id.localeCompare(b.id));
}
