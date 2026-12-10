import assert from "node:assert/strict";
import { test } from "node:test";
import { clampSplit, moveSplit, nextPreset, PRESETS, SPLIT_MAX, SPLIT_MIN, stretch } from "./split.ts";

test("within its limits the divider follows the pointer exactly", () => {
    assert.equal(stretch(SPLIT_MIN), SPLIT_MIN);
    assert.equal(stretch(40), 40);
    assert.equal(stretch(SPLIT_MAX), SPLIT_MAX);
});

test("past a limit it resists more and more, and never goes far", () => {
    const near = stretch(SPLIT_MAX + 5) - SPLIT_MAX;
    const far = stretch(SPLIT_MAX + 50) - SPLIT_MAX;
    assert.ok(near > 0 && near < 5);
    assert.ok(far > near && far < 10);
    assert.ok(Math.abs(stretch(SPLIT_MIN - 5) - (SPLIT_MIN - near)) < 1e-9);
});

test("released past a limit, it comes back to it", () => {
    assert.equal(clampSplit(stretch(95)), SPLIT_MAX);
    assert.equal(clampSplit(stretch(0)), SPLIT_MIN);
});

test("the keyboard moves it within its limits, and leaves other keys alone", () => {
    assert.equal(moveSplit("ArrowLeft", 40), 38);
    assert.equal(moveSplit("ArrowRight", SPLIT_MAX), SPLIT_MAX);
    assert.equal(moveSplit("Home", 40), SPLIT_MIN);
    assert.equal(moveSplit("End", 40), SPLIT_MAX);
    assert.equal(moveSplit("Tab", 40), null);
});

test("a click goes from one width to the next, from wherever the divider is", () => {
    assert.equal(nextPreset(PRESETS[0]), PRESETS[1]);
    assert.equal(nextPreset(PRESETS[0] + 1), PRESETS[1]);
    assert.equal(nextPreset(PRESETS[PRESETS.length - 1]), PRESETS[0]);
});
