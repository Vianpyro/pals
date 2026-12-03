import type { Work } from "@log791/contracts/Work";
import assert from "node:assert/strict";
import { test } from "node:test";
import { codeWork, sameWork, sourceOf } from "./work.ts";

test("the page's code is the Python pack's one file", () => {
    assert.deepEqual(codeWork("print(1)"), {
        type: "code",
        language_pack: "python",
        files: [{ path: "main.py", source: "print(1)" }],
    });
});

test("a draft never written shows no code", () => {
    assert.equal(sourceOf(null), "");
});

test("the page shows its own file of a work", () => {
    const work: Work = {
        type: "code",
        language_pack: "python",
        files: [
            { path: "lib.py", source: "x = 1" },
            { path: "main.py", source: "print(x)" },
        ],
    };
    assert.equal(sourceOf(work), "print(x)");
    assert.equal(sourceOf({ type: "choice", selected: [0] }), "");
});

test("works are compared by what they hold", () => {
    assert.ok(sameWork(codeWork("a"), codeWork("a")));
    assert.ok(sameWork(null, null));
    assert.ok(sameWork({ type: "choice", selected: [0, 2] }, { type: "choice", selected: [0, 2] }));

    assert.ok(!sameWork(codeWork("a"), codeWork("b")));
    assert.ok(!sameWork(codeWork("a"), { type: "code", language_pack: "c", files: [{ path: "main.py", source: "a" }] }));
    assert.ok(!sameWork(codeWork(""), null));
    assert.ok(!sameWork(codeWork(""), { type: "choice", selected: [] }));
    assert.ok(!sameWork({ type: "choice", selected: [0, 2] }, { type: "choice", selected: [0] }));
});
