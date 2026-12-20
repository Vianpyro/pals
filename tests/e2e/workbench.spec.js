// The exercise fills the window. Its panes scroll rather than the page, and each can take all the room
import { expect, expectAccessible, openHistory, test, verdict } from "./fixtures.js";
import { DRAFT, EXERCISE, KEPT, openSumWithFakeApi, SCREENS } from "./screens.js";

const editor = (page) => page.getByLabel("Code Python");
const statement = (page) => page.getByRole("region", { name: "Additionner deux entiers relatifs" });
const submit = (page) => page.getByRole("button", { name: "Soumettre" });
const button = (page, name) => page.getByRole("button", { name, exact: true });
const pageScrolls = (page) => page.evaluate(() => document.documentElement.scrollHeight > innerHeight);

// A 1920×1080 laptop at 150 % less the browser's own bars, then SEB's full screen, then a large one
for (const [width, height] of [
    [1280, 590],
    [1280, 720],
    [1920, 1080],
]) {
    test(`at ${width}×${height} nothing scrolls the page, and submitting stays in sight`, async ({ page }) => {
        await page.setViewportSize({ width, height });
        for (const name of ["exercise-statement", "exercise-failed", "exercise-conflict"]) {
            await SCREENS[name](page);
            expect(await pageScrolls(page), name).toBe(false);
            await expect(submit(page), name).toBeInViewport({ ratio: 1 });
            await expect(verdict(page), name).toBeInViewport({ ratio: 1 });
            expect((await editor(page).locator("..").boundingBox()).height, name).toBeGreaterThan(60);
        }
    });
}

test("a window too low or too narrow scrolls as a page, with nothing to expand", async ({ page }) => {
    await SCREENS["exercise-failed"](page);
    await button(page, "Agrandir l'énoncé").click();
    for (const size of [
        { width: 1280, height: 480 },
        { width: 900, height: 800 },
    ]) {
        await page.setViewportSize(size);
        // Even a pane left expanded in a larger window hides nothing here
        await expect(editor(page)).toBeVisible();
        await expect(statement(page)).toBeVisible();
        await expect(page.getByRole("button", { name: /^(Agrandir|Revenir)/ })).toHaveCount(0);
        expect(await pageScrolls(page)).toBe(true);
    }
});

test("the results stay folded until a submission, then open on it", async ({ page }) => {
    await openSumWithFakeApi(page);
    const toggle = button(page, "Afficher les résultats");
    await expect(toggle).toHaveAttribute("aria-expanded", "false");
    await expect(verdict(page)).toHaveText("Rien n'a encore été soumis.");
    await expect(page.getByRole("tabpanel")).toHaveCount(0);
    await openHistory(page);

    // The server never answers, so what follows shows at the click
    await page.route("**/api/submissions", () => {});
    await editor(page).fill("x");
    await submit(page).click();
    await expect(toggle).toHaveAttribute("aria-expanded", "true");
    await expect(page.getByRole("tab", { name: "Dernière soumission" })).toHaveAttribute("aria-selected", "true");
    await toggle.click();
    await expect(page.getByRole("tabpanel")).toHaveCount(0);
});

test("the arrows go from the latest submission to the earlier ones", async ({ page }) => {
    await openSumWithFakeApi(page);
    await page.getByRole("tab", { name: "Dernière soumission" }).press("ArrowRight");
    await expect(page.getByRole("tab", { name: "Vos soumissions" })).toBeFocused();
    await expect(page.getByRole("tabpanel", { name: "Vos soumissions" })).toBeVisible();
});

test("folded results do not pass off a history that cannot be read as an empty one", async ({ page }) => {
    await openSumWithFakeApi(page);
    await page.route(`${EXERCISE}/submissions`, (route) => route.fulfill({ status: 500 }));
    await page.getByRole("navigation").getByRole("button", { name: /^Laboratoire 3/ }).click();
    await button(page, "Additionner deux entiers relatifs").click();
    await expect(verdict(page)).toHaveText("Historique indisponible (erreur 500).");
});

test("each pane takes all the room and gives it back, the keyboard still on its button", async ({ page }) => {
    await openSumWithFakeApi(page);
    await button(page, "Agrandir l'énoncé").press("Enter");
    await expect(editor(page)).toBeHidden();
    await expect(page.getByRole("separator")).toBeHidden();
    await expect(button(page, "Revenir aux volets")).toBeFocused();
    expect((await statement(page).boundingBox()).width).toBeGreaterThan(1200);
    await page.keyboard.press("Enter");
    await expect(button(page, "Agrandir l'énoncé")).toBeFocused();
    await expect(editor(page)).toBeVisible();

    await button(page, "Agrandir les résultats").click();
    await expect(editor(page)).toBeHidden();
    await expect(page.getByRole("tabpanel")).toBeVisible();
    await button(page, "Afficher les résultats").click();
    await expect(editor(page)).toBeVisible();
    await expect(statement(page)).toBeVisible();
});

const results = (page) => page.getByRole("region", { name: "Résultats", exact: true });

test("the code alone shows the verdict of what it submits beside it, as tall as before", async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 590 });
    await openSumWithFakeApi(page);
    await button(page, "Agrandir le code").click();
    const { height } = await editor(page).locator("..").boundingBox();
    expect((await results(page).boundingBox()).width).toBeLessThan(45);
    await page.route("**/api/submissions", (route) => route.fulfill({ json: { id: "latest" } }));
    await editor(page).fill("x");
    await editor(page).press("Control+Enter");
    await expect(page.getByRole("tabpanel", { name: "Dernière soumission" })).toBeVisible();
    await expect(statement(page)).toBeHidden();
    expect((await editor(page).locator("..").boundingBox()).height).toBe(height);
    const [code, beside] = [await submit(page).boundingBox(), await results(page).boundingBox()];
    expect(beside.x).toBeGreaterThan(code.x + code.width);
    expect(await pageScrolls(page)).toBe(false);
});

test("expanding the code folds the results, and the panes find them as they were", async ({ page }) => {
    await SCREENS["exercise-failed"](page);
    await button(page, "Agrandir le code").click();
    await expect(page.getByRole("tabpanel")).toHaveCount(0);
    // Too narrow for a sentence, so it shows icon and word and the sentence is still read out
    await expect(results(page).getByText("Échoué", { exact: true })).toBeVisible();
    await expect(verdict(page)).toHaveText("Échoué : au moins un test ne passe pas.");
    await button(page, "Revenir aux volets").click();
    await expect(page.getByRole("tabpanel").first()).toBeVisible();
});

test("the folded column opens wherever it is clicked", async ({ page }) => {
    await openSumWithFakeApi(page);
    await button(page, "Agrandir le code").click();
    const { x, y, width, height } = await results(page).boundingBox();
    await page.mouse.click(x + width / 2, y + height - 20);
    await expect(page.getByRole("tabpanel")).toBeVisible();
});

test("the column's divider moves like the statement's, within its own limits", async ({ page }) => {
    await page.emulateMedia({ reducedMotion: "reduce" });
    await openSumWithFakeApi(page);
    await button(page, "Agrandir le code").click();
    await expect(page.getByRole("separator")).toHaveCount(0);
    await button(page, "Afficher les résultats").click();
    const divider = page.getByRole("separator", { name: "Largeur du code" });
    await expect(divider).toHaveAttribute("aria-valuenow", "60");
    const { width } = await results(page).boundingBox();
    await divider.press("Home");
    await expect(divider).toHaveAttribute("aria-valuenow", "40");
    expect((await results(page).boundingBox()).width).toBeGreaterThan(width);
    await divider.press("End");
    await expect(divider).toHaveAttribute("aria-valuenow", "70");
    const cut = () => results(page).evaluate((section) => section.scrollWidth - section.clientWidth);
    expect(await cut()).toBe(0);
});

// The browser's bars taken off, then in full screen
for (const [width, height, columns] of [
    [2560, 950, 3],
    [2560, 1080, 3],
    [3440, 1310, 3],
    [2560, 1310, 2],
    [2560, 1440, 2],
    [1920, 950, 2],
    // As long as a 21:9 one, but without its width
    [1920, 800, 2],
]) {
    test(`at ${width}×${height} the statement, the code and the results make ${columns} columns`, async ({ page }) => {
        await page.setViewportSize({ width, height });
        await SCREENS["exercise-failed"](page);
        const [code, shown] = [await editor(page).locator("..").boundingBox(), await results(page).boundingBox()];
        await expect(statement(page)).toBeVisible();
        expect(shown.x >= code.x + code.width).toBe(columns === 3);
        expect(await pageScrolls(page)).toBe(false);
        if (columns === 3) await expectAccessible(page);
    });
}

test("a draft that is not saved brings the code back over the statement", async ({ page }) => {
    await openSumWithFakeApi(page);
    await page.route(DRAFT, (route) => route.fulfill({ status: 403 }));
    await editor(page).fill("x");
    await button(page, "Agrandir l'énoncé").click();
    await expect(page.getByRole("alert")).toBeVisible();
    await expect(editor(page)).toBeVisible();
});

test("what is typed survives a pane taking all the room", async ({ page }) => {
    await openSumWithFakeApi(page);
    await editor(page).fill("print(1)");
    await button(page, "Agrandir l'énoncé").click();
    await button(page, "Revenir aux volets").click();
    await expect(editor(page)).toHaveText("print(1)");
    await editor(page).press("ControlOrMeta+z");
    await expect(editor(page)).not.toHaveText("print(1)");
});

test("a closed activity shows the code it kept and sends nothing", async ({ page }) => {
    const sent = [];
    page.on("request", (request) => request.method() !== "GET" && sent.push(request.url()));
    await SCREENS["exercise-read-only"](page);
    await expect(page.getByText("Cette activité est fermée.", { exact: false })).toBeVisible();
    await expect(page.getByRole("region", { name: "Code Python" })).toContainText(KEPT.trim().split("\n")[0]);
    await expect(submit(page)).toHaveCount(0);
    await expect(page.getByRole("textbox", { name: "Code Python" })).toHaveCount(0);
    await expect(verdict(page)).toHaveText("Réussi : tous les tests passent.");
    expect(sent).toEqual([]);
});
