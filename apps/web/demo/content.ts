// The exercises the demo ships, from the files of examples/content (instance.ts reads them at build time).
// Hidden cases included: the examples are public. Real course content must never come through here.
import { parse } from "smol-toml";
import type { Case } from "./judging.ts";

type TitledCase = Case & { title: string | null };
export type Exercise = { id: string; statement: string; cases: TitledCase[] };

const STATEMENT = /^(.*\/exercises\/([^/]+))\/statement\.md$/;

// packages/content checks the examples in full: the demo only reads them
type CaseList = { case: { name: string; title?: string }[] };

function readCases(files: Record<string, string>, exercise: string, kind: "visible" | "hidden"): TitledCase[] {
    const dir = `${exercise}/assessment/${kind}`;
    const list = files[`${dir}/cases.toml`];
    if (list === undefined) return [];
    const read = (file: string) => {
        const contents = files[`${dir}/${file}`];
        if (contents === undefined) throw new Error(`Missing file: ${dir}/${file}`);
        return contents;
    };
    return (parse(list) as CaseList).case.map(({ name, title = null }) => ({
        title,
        input: read(`${name}.in`),
        expected: read(`${name}.out`),
        visible: kind === "visible",
    }));
}

/** `files` maps paths to contents. Only Markdown statements: Typst and LaTeX need the publisher. */
export function readExercises(files: Record<string, string>): Exercise[] {
    const exercises: Exercise[] = [];
    for (const [path, statement] of Object.entries(files)) {
        const [, exercise, id] = STATEMENT.exec(path) ?? [];
        if (!exercise || !id) continue;
        // In run order, as packages/content gives them to the judge
        const cases = [...readCases(files, exercise, "visible"), ...readCases(files, exercise, "hidden")];
        exercises.push({ id, statement, cases });
    }
    return exercises.sort((a, b) => a.id.localeCompare(b.id));
}
