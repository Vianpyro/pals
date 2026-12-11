// The exercise fills the window: its panes scroll, not the page, and each can take all the room
import { expect, openHistory, test, verdict } from "./fixtures.js";
import { DRAFT, EXERCISE, openSumWithFakeApi, SCREENS } from "./screens.js";

const editor = (page) => page.getByLabel("Code Python");
const statement = (page) => page.getByRole("region", { name: "Additionner deux entiers relatifs" });
const submit = (page) => page.getByRole("button", { name: "Soumettre" });
const button = (page, name) => page.getByRole("button", { name, exact: true });
const pageScrolls = (page) => page.evaluate(() => document.documentElement.scrollHeight > innerHeight);

// A 1920×1080 laptop at 150 %, less the browser's own bars; then SEB's full screen; then a large one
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
    // Reading the earlier runs does not hide the next one
    await openHistory(page);

    // At the click, whatever the server's answer takes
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

test("the code alone still shows the verdict of what it submits", async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 720 });
    await openSumWithFakeApi(page);
    await button(page, "Agrandir le code").click();
    await page.route("**/api/submissions", (route) => route.fulfill({ json: { id: "latest" } }));
    await editor(page).fill("x");
    await editor(page).press("Control+Enter");
    await expect(page.getByRole("tabpanel", { name: "Dernière soumission" })).toBeVisible();
    await expect(statement(page)).toBeHidden();
    await expect(editor(page)).toBeVisible();
});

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
