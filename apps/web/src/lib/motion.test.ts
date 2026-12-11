import assert from "node:assert/strict";
import { test } from "node:test";
import { changed, milliseconds, staggerDelays } from "./motion.ts";

test("a short list staggers one step apart", () => {
    assert.deepEqual(staggerDelays(4, 30, 120), [0, 30, 60, 90]);
});

test("a longer list tightens its steps to end within 300 ms", () => {
    const delays = staggerDelays(12, 30, 120);
    assert.equal(delays.length, 12);
    assert.ok(delays[11] + 120 <= 300);
});

test("past 12 items, a list does not stagger", () => {
    assert.deepEqual(staggerDelays(13, 30, 120), []);
});

test("a duration reads the same before and after the build shortens it", () => {
    assert.equal(milliseconds("120ms"), 120);
    assert.equal(milliseconds(".12s"), 120);
    assert.equal(milliseconds("0s"), 0);
});

test("a change in place tints, a first render or the same value does not", () => {
    const element = { dataset: {} } as HTMLElement;
    changed("waiting")(element);
    assert.equal(element.dataset.tint, "");
    changed("waiting")(element);
    assert.equal(element.dataset.tint, "");
    changed("running")(element);
    assert.equal(element.dataset.tint, "a");
    changed("done")(element);
    assert.equal(element.dataset.tint, "b");
});
