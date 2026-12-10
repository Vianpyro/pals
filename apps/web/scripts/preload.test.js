import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { test } from "node:test";

// Vite leaves a preload it cannot find untouched, so a broken path would ship as a 404
test("every preload in index.html points to a file", () => {
    const page = new URL("../src/index.html", import.meta.url);
    const hrefs = [...readFileSync(page, "utf8").matchAll(/<link rel="preload" href="([^"]+)"/g)].map(([, href]) => href);
    assert.ok(hrefs.length > 0);
    assert.deepEqual(hrefs.filter((href) => !existsSync(fileURLToPath(new URL(href, page)))), []);
});
