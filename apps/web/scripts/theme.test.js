import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { runInNewContext } from "node:vm";

const script = readFileSync(new URL("../src/public/theme.js", import.meta.url), "utf8");

function themeFor(cookie) {
    const dataset = {};
    runInNewContext(script, { document: { cookie, documentElement: { dataset } } });
    return dataset.theme;
}

test("a light or dark choice is applied", () => {
    assert.equal(themeFor("__Host-theme=dark"), "dark");
    assert.equal(themeFor("other=1; __Host-theme=light; last=2"), "light");
});

test("the system's choice, no cookie or a forged value leave the device's theme", () => {
    assert.equal(themeFor("__Host-theme=system"), undefined);
    assert.equal(themeFor(""), undefined);
    assert.equal(themeFor("__Host-theme=dark-x"), undefined);
    assert.equal(themeFor("x__Host-theme=dark"), undefined);
});
