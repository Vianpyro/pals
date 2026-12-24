import assert from "node:assert/strict";
import { test } from "node:test";
import { readActivities, readExercises } from "./content.ts";

const root = "../../../examples/content/exercises";
const manifest = 'title = "Somme"\n[code]\n';
const declared = (...names: string[]) => names.map((name) => `[[case]]\nname = "${name}"\ntitle = "Case ${name}"\n`).join("\n");

test("reads each exercise with its statement and its visible and hidden cases", () => {
    const exercises = readExercises({
        [`${root}/sum/exercise.toml`]: manifest,
        [`${root}/sum/statement.md`]: "# Somme",
        [`${root}/sum/assessment/visible/cases.toml`]: declared("basic"),
        [`${root}/sum/assessment/visible/basic.in`]: "1 2\n",
        [`${root}/sum/assessment/visible/basic.out`]: "3\n",
        [`${root}/sum/assessment/hidden/cases.toml`]: declared("large"),
        [`${root}/sum/assessment/hidden/large.in`]: "2 2\n",
        [`${root}/sum/assessment/hidden/large.out`]: "4\n",
    });

    assert.deepEqual(exercises, [
        {
            id: "sum",
            title: "Somme",
            statement: "# Somme",
            cases: [
                { title: "Case basic", input: "1 2\n", expected: "3\n", visible: true },
                { title: "Case large", input: "2 2\n", expected: "4\n", visible: false },
            ],
            compare: "lines",
        },
    ]);
});

test("puts the visible cases first, each kind in the order of its list, as the judge runs them", () => {
    const [{ cases }] = readExercises({
        [`${root}/sum/exercise.toml`]: manifest,
        [`${root}/sum/statement.md`]: "",
        [`${root}/sum/assessment/hidden/cases.toml`]: declared("a"),
        [`${root}/sum/assessment/hidden/a.in`]: "hidden a",
        [`${root}/sum/assessment/hidden/a.out`]: "",
        [`${root}/sum/assessment/visible/cases.toml`]: declared("c", "b"),
        [`${root}/sum/assessment/visible/b.in`]: "visible b",
        [`${root}/sum/assessment/visible/b.out`]: "",
        [`${root}/sum/assessment/visible/c.in`]: "visible c",
        [`${root}/sum/assessment/visible/c.out`]: "",
    });
    assert.deepEqual(
        cases.map(({ input }) => input),
        ["visible c", "visible b", "hidden a"],
    );
});

test("a case may have no title", () => {
    const [{ cases }] = readExercises({
        [`${root}/sum/exercise.toml`]: manifest,
        [`${root}/sum/statement.md`]: "",
        [`${root}/sum/assessment/visible/cases.toml`]: "[[case]]\nname = \"basic\"\n",
        [`${root}/sum/assessment/visible/basic.in`]: "1 2\n",
        [`${root}/sum/assessment/visible/basic.out`]: "3\n",
    });
    assert.equal(cases[0].title, null);
});

test("leaves out a generated case, which has no file", () => {
    const [{ cases }] = readExercises({
        [`${root}/sum/exercise.toml`]: manifest,
        [`${root}/sum/statement.md`]: "",
        [`${root}/sum/assessment/hidden/cases.toml`]: `${declared("a")}\n${declared("large")}generate = { by = "random", seed = 7 }\n`,
        [`${root}/sum/assessment/hidden/a.in`]: "1 2\n",
        [`${root}/sum/assessment/hidden/a.out`]: "3\n",
    });
    assert.deepEqual(
        cases.map(({ title }) => title),
        ["Case a"],
    );
});

test("lists the exercises in order of their identifiers", () => {
    const exercises = readExercises({
        [`${root}/zeta/exercise.toml`]: manifest,
        [`${root}/zeta/statement.md`]: "",
        [`${root}/alpha/exercise.toml`]: manifest,
        [`${root}/alpha/statement.md`]: "",
    });
    assert.deepEqual(
        exercises.map((exercise) => exercise.id),
        ["alpha", "zeta"],
    );
});

test("refuses an exercise without a manifest", () => {
    assert.throws(() => readExercises({ [`${root}/sum/statement.md`]: "" }), /sum\/exercise\.toml/);
});

test("refuses a case whose expected output is missing", () => {
    assert.throws(
        () =>
            readExercises({
                [`${root}/sum/exercise.toml`]: manifest,
                [`${root}/sum/statement.md`]: "",
                [`${root}/sum/assessment/visible/cases.toml`]: declared("basic"),
                [`${root}/sum/assessment/visible/basic.in`]: "1 2\n",
            }),
        /sum.*basic\.out/,
    );
});

test("reads each activity with its title and one exercise per slot, in order of identifiers", () => {
    const activities = "../../../examples/content/activities";
    const pool = (...ids: string[]) => `[[slots]]\npool = [${ids.map((id) => `"${id}"`).join(", ")}]\n`;
    assert.deepEqual(
        readActivities({
            [`${activities}/weekly.toml`]: `title = "Hebdo"\n${pool("product", "sum")}${pool("average")}`,
            [`${activities}/sum.toml`]: `title = "Somme"\n${pool("sum")}`,
            [`${root}/sum/statement.md`]: "",
        }),
        [
            { id: "sum", title: "Somme", exercises: ["sum"] },
            { id: "weekly", title: "Hebdo", exercises: ["product", "average"] },
        ],
    );
});
