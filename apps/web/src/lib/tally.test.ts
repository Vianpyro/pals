import { SearchQuery } from "@codemirror/search";
import { EditorState } from "@codemirror/state";
import assert from "node:assert/strict";
import { test } from "node:test";
import { MOST, tally } from "./tally.ts";

const count = (doc: string, search: string, anchor = 0, head = anchor, options = {}) =>
    tally(EditorState.create({ doc, selection: { anchor, head } }), new SearchQuery({ search, literal: true, ...options }));

test("nothing is counted before something is searched", () => {
    assert.deepEqual(count("abc", ""), { kind: "idle" });
});

test("counts the matches, and which one is selected", () => {
    assert.deepEqual(count("n = N + n", "n"), { kind: "found", total: 3, current: null });
    assert.deepEqual(count("n = N + n", "n", 4, 5), { kind: "found", total: 3, current: 2 });
    assert.deepEqual(count("n = N + n", "x"), { kind: "found", total: 0, current: null });
});

test("a name is found alone, in its case", () => {
    assert.deepEqual(count("n = N + min(n)", "n", 0, 0, { caseSensitive: true, wholeWord: true }), { kind: "found", total: 2, current: null });
});

test("stops counting past the most it tells", () => {
    assert.deepEqual(count("a".repeat(MOST), "a"), { kind: "found", total: MOST, current: null });
    assert.deepEqual(count("a".repeat(MOST + 1), "a"), { kind: "many" });
});
