import type { ThemePreference } from "@log791/contracts/ThemePreference";
import type { Failure, Outcome } from "@log791/ui/api";
import assert from "node:assert/strict";
import { test } from "node:test";
import { nextTheme, showTheme, shownTheme, themeSaver } from "./theme.ts";

const refusal: Failure = { kind: "status", status: 500 };

// Answers each save when the test says so, in any order
function server() {
    const order: ThemePreference[] = [];
    const answers: ((outcome: Outcome<undefined>) => void)[] = [];
    const save = (theme: ThemePreference) => {
        order.push(theme);
        return new Promise<Outcome<undefined>>((resolve) => answers.push(resolve));
    };
    const answer = async (outcome: Outcome<undefined>) => {
        await new Promise(setImmediate);
        answers.shift()?.(outcome);
        await new Promise(setImmediate);
    };
    return { order, save, accept: () => answer({ ok: true, value: undefined }), refuse: () => answer({ ok: false, failure: refusal }) };
}

test("the toggle cycles system, light, dark", () => {
    assert.equal(nextTheme("system"), "light");
    assert.equal(nextTheme("light"), "dark");
    assert.equal(nextTheme("dark"), "system");
});

test("the device's theme is shown as no attribute", () => {
    const dataset: DOMStringMap = {};
    showTheme("dark", dataset);
    assert.equal(shownTheme(dataset), "dark");
    showTheme("system", dataset);
    assert.deepEqual(dataset, {});
    assert.equal(shownTheme({ theme: "blue" }), "system");
});

test("choices are saved one after another, in the order made", async () => {
    const { order, save, accept } = server();
    const saver = themeSaver(save, () => assert.fail("nothing was refused"));
    saver.choose("light");
    saver.choose("dark");
    await accept();
    assert.deepEqual(order, ["light", "dark"]);
    await accept();
    await saver.flush();
});

test("a refused last choice hands back the last theme saved", async () => {
    const { save, accept, refuse } = server();
    const refused: [ThemePreference, Failure][] = [];
    const saver = themeSaver(save, (saved, failure) => refused.push([saved, failure]));
    saver.known("system");
    saver.choose("light");
    saver.choose("dark");
    await accept();
    await refuse();
    await saver.flush();
    assert.deepEqual(refused, [["light", refusal]]);
});

test("a refusal a later choice follows is left to that choice", async () => {
    const { save, accept, refuse } = server();
    const saver = themeSaver(save, () => assert.fail("the last choice was saved"));
    saver.choose("light");
    saver.choose("dark");
    await refuse();
    await accept();
    await saver.flush();
});
