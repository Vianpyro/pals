import assert from "node:assert/strict";
import { afterEach, test } from "node:test";
import { changed, navigate, staggerDelays } from "./motion.ts";

const realDocument = globalThis.document;
afterEach(() => {
    globalThis.document = realDocument;
});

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

test("without view transitions, a navigation applies at once", () => {
    globalThis.document = {} as Document;
    let applied = false;
    navigate(() => (applied = true));
    assert.ok(applied);
});

test("a new navigation skips the transition still running", async () => {
    const skipped: number[] = [];
    let started = 0;
    globalThis.document = {
        startViewTransition(update: () => Promise<void>) {
            const id = ++started;
            void update();
            return { skipTransition: () => skipped.push(id), ready: Promise.resolve() };
        },
    } as unknown as Document;
    const applied: string[] = [];
    navigate(() => applied.push("catalog"));
    navigate(() => applied.push("exercise"));
    assert.deepEqual(applied, ["catalog", "exercise"]);
    assert.deepEqual(skipped, [1]);
});
