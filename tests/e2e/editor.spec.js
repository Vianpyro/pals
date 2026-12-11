// The code editor (ADR-0034) on both engines of Safe Exam Browser, under the real CSP
import { devices } from "@playwright/test";
import { expect, expectAccessible, test } from "./fixtures.js";
import { DRAFT, EXERCISE, openSumWithFakeApi } from "./screens.js";

const editor = (page) => page.getByLabel("Code Python");
const lines = (page) => editor(page).locator(".cm-line");
const colourOf = (locator) => locator.evaluate((element) => getComputedStyle(element).color);
const focused = (page) => expect(editor(page)).toBeFocused();

/** Holds `source` as the student's draft, and gives each version saved from then on */
async function openDraft(page, source) {
    const saves = [];
    await openSumWithFakeApi(page);
    await page.route(DRAFT, (route) => {
        if (route.request().method() === "PUT") saves.push(route.request().postDataJSON().work.files[0].source);
        return route.fulfill({
            json: { revision: 1, work: { type: "code", language_pack: "python", files: [{ path: "main.py", source }] } },
        });
    });
    await page.reload();
    await page.getByRole("button", { name: /^Laboratoire 3/ }).click();
    await page.getByRole("button", { name: "Additionner deux entiers relatifs" }).click();
    await expect(editor(page)).toBeVisible();
    return saves;
}

test("Tab indents, and Escape then Tab leaves, however long it takes", async ({ page }) => {
    await openDraft(page, "pass");
    await expect(editor(page)).toHaveAccessibleDescription(/^Échap, puis Tab, pour sortir de l'éditeur/);
    await editor(page).press("ControlOrMeta+Home");
    await editor(page).press("Tab");
    await expect(lines(page)).toHaveText([/^    pass$/]);
    await focused(page);

    await page.keyboard.press("Escape");
    // Past CodeMirror's own two seconds
    await page.waitForTimeout(2_500);
    await page.keyboard.press("Tab");
    await expect(page.getByRole("button", { name: "Soumettre" })).toBeFocused();

    // Back in, Tab indents again
    await page.keyboard.press("Shift+Tab");
    await focused(page);
    await page.keyboard.press("Tab");
    await focused(page);

    await page.keyboard.press("Escape");
    await page.keyboard.press("Shift+Tab");
    await expect(page.getByRole("button", { name: "Agrandir le code" })).toBeFocused();
});

test("typing keeps the indentation, undo takes it back, and each is saved", async ({ page }) => {
    const saves = await openDraft(page, "");
    await editor(page).click();
    await page.keyboard.type("def f():\nreturn 1");
    await expect.poll(() => saves.at(-1)).toBe("def f():\n    return 1");
    await page.keyboard.press("ControlOrMeta+z");
    await expect.poll(() => saves.at(-1)).not.toBe("def f():\n    return 1");
});

test("a draft opens as it was saved, without saving it again", async ({ page }) => {
    const saves = await openDraft(page, "a = 1\r\nb = 2\r\n");
    await expect(lines(page)).toHaveText(["a = 1", "b = 2", ""]);
    await page.waitForTimeout(1_500);
    expect(saves).toEqual([]);
});

// Chrome on Android takes its text through an API of its own, which CodeMirror uses nowhere else
test.describe("on Android", () => {
    const { userAgent, viewport, isMobile, hasTouch } = devices["Pixel 7"];
    test.use({ userAgent, viewport, isMobile, hasTouch });

    test.skip(({ browserName }) => browserName !== "chromium", "Chrome's alone");

    test("what is typed stays in order", async ({ page }) => {
        await openDraft(page, "");
        await editor(page).tap();
        await page.keyboard.type("import sys\nprint(sum(f(x)))", { delay: 60 });
        await expect(lines(page)).toHaveText(["import sys", "print(sum(f(x)))"]);
    });
});

test("several lines are pasted whole", async ({ page }) => {
    const saves = await openDraft(page, "");
    const code = "import sys\n\nfor line in sys.stdin:\n    print(line)\n";
    await editor(page).evaluate((element, text) => {
        const clipboardData = new DataTransfer();
        clipboardData.setData("text/plain", text);
        element.dispatchEvent(new ClipboardEvent("paste", { clipboardData, bubbles: true, cancelable: true, composed: true }));
    }, code);
    await expect.poll(() => saves.at(-1)).toBe(code);
});

test("the editor and the statement colour a language alike, with no ligature", async ({ page }) => {
    await page.route(`${EXERCISE}/statement`, (route) => route.fulfill({ body: "Lire deux entiers." }));
    await openDraft(page, "return a != b");
    await page.route(`${EXERCISE}/statement`, (route) =>
        route.fulfill({ body: "Lire deux entiers.\n\n```python\nreturn a != b\n```\n\n```console\nreturn\n```\n" }),
    );
    await page.getByRole("navigation").getByRole("button", { name: /^Laboratoire 3/ }).click();
    await page.getByRole("button", { name: "Additionner deux entiers relatifs" }).click();

    const [statement, typed] = [page.locator("pre .tok-keyword"), editor(page).locator(".tok-keyword")];
    await expect(statement).toHaveText("return");
    await expect(typed).toHaveText("return");
    expect(await colourOf(typed)).toBe(await colourOf(statement));
    expect(await colourOf(typed)).not.toBe(await colourOf(editor(page)));
    expect(await editor(page).evaluate((element) => getComputedStyle(element).fontVariantLigatures)).toBe("none");
});

test("a grammar that does not arrive leaves an editor in plain text", async ({ page }) => {
    let refused = 0;
    await page.route("**/assets/*.js", async (route) => {
        const response = await route.fetch();
        // The build names grammars by a hash: Python's is the one that knows this keyword
        if (!(await response.text()).includes("nonlocal")) return route.fulfill({ response });
        refused++;
        return route.abort();
    });
    const saves = await openDraft(page, "return");
    await expect.poll(() => refused).toBeGreaterThan(0);
    await editor(page).press("ControlOrMeta+End");
    await page.keyboard.type(" 1");
    await expect.poll(() => saves.at(-1)).toBe("return 1");
    await expect(editor(page).locator("[class^=tok-]")).toHaveCount(0);
});

test("a long program is accessible and scrolls inside its frame", async ({ page }) => {
    await openDraft(page, Array.from({ length: 300 }, (_, index) => `value_${index} = "${"x".repeat(200)}"  # line`).join("\n"));
    await editor(page).press("ControlOrMeta+End");
    await expect(lines(page).last()).toContainText("value_299");
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(page.viewportSize().width);
    await expectAccessible(page);
});

test.describe("search", () => {
    const panel = (page) => page.getByRole("search", { name: "Rechercher dans le code" });
    const find = (page) => panel(page).getByRole("textbox", { name: "Rechercher" });
    const count = (page) => panel(page).getByRole("status");
    const press = (page, name) => panel(page).getByRole("button", { name, exact: true }).click();

    test("finds what is far off screen, and never submits the code", async ({ page }) => {
        let submitted = 0;
        await page.route("**/api/submissions", (route) => {
            submitted++;
            return route.fulfill({ status: 422 });
        });
        await openDraft(page, `${"pass\n".repeat(400)}needle = 1\nNEEDLE = 2\n`);
        await expect(editor(page).getByText("needle")).toHaveCount(0);
        await editor(page).press("ControlOrMeta+f");
        await expect(find(page)).toBeFocused();
        await page.keyboard.type("needle");
        await expect(count(page)).toHaveText("2 résultats");
        await page.keyboard.press("Enter");
        await expect(count(page)).toHaveText("1 sur 2");
        await expect(editor(page).getByText("needle", { exact: true })).toBeInViewport();
        await page.keyboard.press("Enter");
        await expect(count(page)).toHaveText("2 sur 2");
        await page.keyboard.press("Shift+Enter");
        await expect(count(page)).toHaveText("1 sur 2");

        await page.keyboard.press("Escape");
        await expect(panel(page)).toHaveCount(0);
        await focused(page);
        await page.keyboard.type("pin");
        await expect(lines(page).filter({ hasText: "pin = 1" })).toHaveCount(1);
        expect(submitted).toBe(0);
    });

    test("renames a variable and nothing else, saves it, and undoes it at once", async ({ page }) => {
        const code = "n = 1\nN = min(n, 2)\nprint('non', n)";
        const saves = await openDraft(page, code);
        await editor(page).press("ControlOrMeta+f");
        await press(page, "Remplacer…");
        await press(page, "Respecter la casse");
        await press(page, "Mot entier");
        await find(page).fill("n");
        await expect(count(page)).toHaveText("3 résultats");
        await panel(page).getByRole("textbox", { name: "Remplacer par" }).fill("total");
        await press(page, "Tout remplacer");
        await expect.poll(() => saves.at(-1)).toBe("total = 1\nN = min(total, 2)\nprint('non', total)");
        await expect(count(page)).toHaveText("Aucun résultat");
        await editor(page).press("ControlOrMeta+z");
        await expect.poll(() => saves.at(-1)).toBe(code);
    });

    test("replaces one match at a time, with Enter", async ({ page }) => {
        const saves = await openDraft(page, "a\na\na");
        await editor(page).press("ControlOrMeta+f");
        await page.keyboard.type("a");
        await page.keyboard.press("Enter");
        await press(page, "Remplacer…");
        await panel(page).getByRole("textbox", { name: "Remplacer par" }).fill("b");
        const first = await count(page).textContent();
        expect(first).toMatch(/^\d sur 3$/);
        await page.keyboard.press("Enter");
        await expect(count(page)).toHaveText(/ sur 2$/);
        await expect.poll(() => saves.at(-1)?.replace(/[^b]/g, "")).toBe("b");
    });

    test("Escape in the code closes it, and Tab then leaves", async ({ page }) => {
        await openDraft(page, "pass");
        await editor(page).press("ControlOrMeta+f");
        await editor(page).focus();
        await page.keyboard.press("Escape");
        await expect(panel(page)).toHaveCount(0);
        await page.keyboard.press("Tab");
        await expect(page.getByRole("button", { name: "Soumettre" })).toBeFocused();
    });
});
