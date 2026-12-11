import assert from "node:assert/strict";
import { test } from "node:test";
import { drawerOf, focusOn, leaveFocus, START, withCode, withDrawer, type Layout } from "./layout.ts";

const open = withDrawer(START, "open");

test("the results start folded, and a submission opens them where the student is", () => {
    assert.equal(drawerOf(START), "folded");
    assert.deepEqual(open, { kind: "split", drawer: "open" });
    assert.deepEqual(withDrawer(focusOn(START, "code"), "open"), { kind: "focus", pane: "code", drawer: "open", back: "open" });
});

test("leaving a pane's focus finds the results as they were", () => {
    for (const pane of ["statement", "code"] as const) {
        assert.deepEqual(leaveFocus(focusOn(START, pane)), START);
        assert.deepEqual(leaveFocus(focusOn(open, pane)), open);
    }
});

test("the code alone folds the results, until a submission or the student says otherwise", () => {
    const alone = focusOn(open, "code");
    assert.equal(drawerOf(alone), "folded");
    assert.deepEqual(leaveFocus(withDrawer(focusOn(START, "code"), "open")), open);
    assert.deepEqual(leaveFocus(withDrawer(withDrawer(alone, "open"), "folded")), START);
});

test("the results alone are open: folding them brings the code back", () => {
    const alone = focusOn(START, "results");
    assert.equal(drawerOf(alone), "open");
    assert.deepEqual(withDrawer(alone, "open"), alone);
    assert.deepEqual(withDrawer(alone, "folded"), START);
    assert.deepEqual(leaveFocus(alone), open);
});

test("the code is shown again only where it was hidden", () => {
    const hidden: Layout[] = [focusOn(START, "statement"), focusOn(START, "results")];
    for (const layout of hidden) assert.equal(withCode(layout).kind, "split");
    const shown: Layout[] = [START, open, focusOn(open, "code")];
    for (const layout of shown) assert.equal(withCode(layout), layout);
});
