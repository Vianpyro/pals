import assert from "node:assert/strict";
import { test } from "node:test";
import { clampSplit, CODE, moveSplit, nextPreset, STATEMENT, stretch } from "./split.ts";

const { min: SPLIT_MIN, max: SPLIT_MAX, presets: PRESETS } = STATEMENT;

test("within its limits the divider follows the pointer exactly", () => {
    assert.equal(stretch(STATEMENT, SPLIT_MIN), SPLIT_MIN);
    assert.equal(stretch(STATEMENT, 40), 40);
    assert.equal(stretch(STATEMENT, SPLIT_MAX), SPLIT_MAX);
});

test("past a limit it resists more and more, and never goes far", () => {
    const near = stretch(STATEMENT, SPLIT_MAX + 5) - SPLIT_MAX;
    const far = stretch(STATEMENT, SPLIT_MAX + 50) - SPLIT_MAX;
    assert.ok(near > 0 && near < 5);
    assert.ok(far > near && far < 10);
    assert.ok(Math.abs(stretch(STATEMENT, SPLIT_MIN - 5) - (SPLIT_MIN - near)) < 1e-9);
});

test("released past a limit, it comes back to it", () => {
    assert.equal(clampSplit(STATEMENT, stretch(STATEMENT, 95)), SPLIT_MAX);
    assert.equal(clampSplit(STATEMENT, stretch(STATEMENT, 0)), SPLIT_MIN);
});

test("the keyboard moves it within its limits, and leaves other keys alone", () => {
    assert.equal(moveSplit(STATEMENT, "ArrowLeft", 40), 38);
    assert.equal(moveSplit(STATEMENT, "ArrowRight", SPLIT_MAX), SPLIT_MAX);
    assert.equal(moveSplit(STATEMENT, "Home", 40), SPLIT_MIN);
    assert.equal(moveSplit(STATEMENT, "End", 40), SPLIT_MAX);
    assert.equal(moveSplit(STATEMENT, "Tab", 40), null);
});

test("a click goes from one width to the next, from wherever the divider is", () => {
    assert.equal(nextPreset(STATEMENT, PRESETS[0]), PRESETS[1]);
    assert.equal(nextPreset(STATEMENT, PRESETS[0] + 1), PRESETS[1]);
    assert.equal(nextPreset(STATEMENT, PRESETS[PRESETS.length - 1]), PRESETS[0]);
});

test("every divider starts on one of its presets, all within its limits", () => {
    for (const range of [STATEMENT, CODE]) {
        assert.ok(range.presets.includes(range.start));
        for (const preset of range.presets) assert.equal(clampSplit(range, preset), preset);
    }
});
