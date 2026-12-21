// The student's journey against the real API and judge, the safety net of the Svelte rewrite (spec D14).
// Elements are found by role and accessible name, which the rewrite must keep.
import { cases, COURSE, expect, expectAccessible, openHistory, signIn, test, verdict } from "./fixtures.js";

const SOLUTION = "import sys\nprint(sum(map(int, sys.stdin.read().split())))\n";
// The judge's first run of the day starts its sandbox, so allow more than the default 5 s
const VERDICT = { timeout: 60_000 };

async function openSum(page) {
    await page.getByRole("button", { name: "Somme" }).click();
    await page.getByRole("list", { name: "Somme" }).getByRole("button", { name: "Somme de deux entiers" }).click();
    await expect(page.getByText("Lire deux entiers sur une ligne")).toBeVisible();
}

test("the sign-in form, the home page and the catalog are accessible", async ({ page, student }) => {
    await page.goto("/");
    await expect(page.getByRole("button", { name: "Se connecter" })).toBeVisible();
    await expectAccessible(page);

    await signIn(page, student);
    await expect(page.getByRole("list", { name: "Activités" }).getByRole("button", { name: "Somme" })).toBeEnabled();
    await expectAccessible(page);

    await page.getByRole("navigation").getByRole("button", { name: "Mes cours" }).click();
    await expect(page.getByRole("list", { name: "Mes cours" }).getByRole("button", { name: COURSE.title })).toBeVisible();
    await expectAccessible(page);
});

test("the address names the open course, for Back, Forward and a reload", async ({ page, student }) => {
    await signIn(page, student);
    await expect(page).toHaveURL(/^https:\/\/localhost\/\?space=log200-a26$/);
    await page.getByRole("navigation").getByRole("button", { name: "Mes cours" }).click();
    await expect(page).toHaveURL(/^https:\/\/localhost\/$/);

    await page.goBack();
    await expect(page.getByRole("list", { name: "Activités" })).toBeVisible();
    await page.reload();
    await expect(page.getByRole("list", { name: "Activités" })).toBeVisible();
    await page.goBack();
    await expect(page.getByRole("list", { name: "Mes cours" })).toBeVisible();
    await page.goForward();
    await expect(page.getByRole("list", { name: "Activités" })).toBeVisible();
});

test("a wrong password is refused", async ({ page, student }) => {
    await page.goto("/");
    await page.getByLabel("Identifiant").fill(student);
    await page.getByLabel("Mot de passe").fill("not-the-password");
    await page.getByRole("button", { name: "Se connecter" }).click();
    await expect(page.getByRole("alert")).toHaveText("Identifiant ou mot de passe refusé.");
    await expect(page.getByLabel("Mot de passe")).toBeFocused();
    await expect(page.getByLabel("Mot de passe")).toHaveAttribute("aria-invalid", "true");
    await expect(page.getByRole("button", { name: "Se connecter" })).toBeVisible();
});

test("an account in no space finds an empty home page, not an error", async ({ page }) => {
    await page.goto("/");
    // Signs in, but demo.sh leaves it off the space's roster
    await page.getByLabel("Identifiant").fill("admin1");
    await page.getByLabel("Mot de passe").fill("pals-dev");
    await page.getByRole("button", { name: "Se connecter" }).click();
    await expect(page.getByText("Vous n'êtes inscrit à aucun cours pour l'instant.")).toBeVisible();
    await expect(page.getByRole("alert")).toHaveCount(0);
    await page.getByRole("button", { name: "Se déconnecter" }).click();
    await expect(page.getByLabel("Identifiant")).toBeVisible();
});

test("an OpenID provider signs the student in, back where they were", async ({ page }) => {
    await page.goto("/?space=log200-a26");
    await expectAccessible(page);
    await page.getByRole("link", { name: "Se connecter avec Dex" }).click();
    await page.locator("#login").fill("etudiant3@pals.local");
    await page.locator("#password").fill("pals-dev");
    await page.locator("#submit-login").click();
    // A course it is not in, so the home page says so and the address no longer names it
    await expect(page.getByRole("alert")).toHaveText("Vous n'êtes pas inscrit à ce cours.");
    await expect(page).toHaveURL(/^https:\/\/localhost\/$/);
    await expect(page.getByText("Vous n'êtes inscrit à aucun cours pour l'instant.")).toBeVisible();
    await page.getByRole("button", { name: "Se déconnecter" }).click();
    await expect(page.getByRole("link", { name: "Se connecter avec Dex" })).toBeVisible();
});

test("a person a roster lists by email joins the course at their first OpenID sign-in", async ({ page }) => {
    await page.goto("/?space=log200-a26");
    await page.getByRole("link", { name: "Se connecter avec Dex" }).click();
    await page.locator("#login").fill("etudiant4@pals.local");
    await page.locator("#password").fill("pals-dev");
    await page.locator("#submit-login").click();
    await expect(page).toHaveURL(/^https:\/\/localhost\/\?space=log200-a26$/);
    await expect(page.getByRole("list", { name: "Activités" }).getByRole("button", { name: "Somme" })).toBeEnabled();
    await page.getByRole("button", { name: "Se déconnecter" }).click();
    await expect(page.getByRole("link", { name: "Se connecter avec Dex" })).toBeVisible();
});

test("an OpenID sign-in that came back expired says so once", async ({ page }) => {
    await page.goto("/?sign-in=expired");
    await expect(page.getByRole("alert")).toHaveText("La connexion a pris trop de temps ou a été ouverte ailleurs. Réessayez.");
    await expect(page).toHaveURL(/^https:\/\/localhost\/$/);
    await page.reload();
    await expect(page.getByRole("button", { name: "Se connecter" })).toBeVisible();
    await expect(page.getByRole("alert")).toHaveCount(0);
});

test("a correct program passes and is listed first in the history", async ({ page, student }) => {
    test.slow(); // the judge runs every case in a sandbox
    // The verdict comes over the event stream through nginx, so nothing polls the run
    const polled = [];
    page.on("request", (request) => {
        if (/\/api\/submissions\/[0-9a-f-]{36}$/.test(request.url())) polled.push(request.url());
    });
    await signIn(page, student);
    const read = page.waitForResponse((response) => response.request().method() === "GET" && response.url().endsWith("/submissions"));
    await openSum(page);
    const before = (await (await read).json()).length;

    await page.getByLabel("Code Python").fill(SOLUTION);
    await page.getByRole("button", { name: "Soumettre" }).click();

    await expect(verdict(page)).toHaveText("Réussi : tous les tests passent.", VERDICT);
    const history = await openHistory(page);
    await expect(history).toHaveCount(before + 1);
    await expect(history.first()).toContainText("Réussi");
    expect(polled).toEqual([]);
    await expectAccessible(page);
});

test("without the event stream, the verdict still arrives by polling", async ({ page, student }) => {
    test.slow();
    // As from an API without the stream. The browser gives up on it and the page polls (ADR-0008)
    await page.route("**/api/events", (route) => route.fulfill({ status: 404 }));
    await signIn(page, student);
    await openSum(page);
    await page.getByLabel("Code Python").fill(SOLUTION);
    await page.getByRole("button", { name: "Soumettre" }).click();
    await expect(verdict(page)).toHaveText("Réussi : tous les tests passent.", VERDICT);
});

test("a wrong program fails", async ({ page, student }) => {
    test.slow();
    await signIn(page, student);
    await openSum(page);
    await page.getByLabel("Code Python").fill("print(0)\n");
    await page.getByRole("button", { name: "Soumettre" }).click();
    await expect(verdict(page)).toHaveText("Échoué : au moins un test ne passe pas.", VERDICT);
    await expect(cases(page)).toHaveText([
        "Deux entiers positifs : mauvaise réponse",
        "Deux entiers négatifs : mauvaise réponse",
    ]);
    await expectAccessible(page);
});

// Drafts are tested here rather than in a file of their own, because files run in parallel and another
// test of the same student writing the same draft would turn this file's saves into conflicts.
const editor = (page) => page.getByLabel("Code Python");
// An empty frame until the draft is read
const opened = (page) => expect(editor(page)).toBeVisible();
const saved = (page) => expect(editor(page)).toHaveAccessibleDescription(/Brouillon enregistré\.$/);

test("the draft is found again after a reload", async ({ page, student }) => {
    const code = `print(${Date.now()})\n`;
    await signIn(page, student);
    await openSum(page);
    await editor(page).fill(code);
    await expect(editor(page)).toHaveAccessibleDescription(/Enregistrement du brouillon…$/);
    await saved(page);

    await page.reload();
    await openSum(page);
    await expect(editor(page)).toHaveText(code);
});

test("a draft saved from another tab meanwhile lets the student choose", async ({ context, page, student }) => {
    await signIn(page, student);
    await openSum(page);
    await opened(page); // its revision read before the other tab writes
    const other = await context.newPage(); // same session
    await other.goto("/?space=log200-a26");
    await openSum(other);
    await opened(other);

    const theirs = `print("other tab ${Date.now()}")\n`;
    await other.getByLabel("Code Python").fill(theirs);
    await saved(other);
    const mine = `print("this tab ${Date.now()}")\n`;
    await editor(page).fill(mine);

    await expect(page.getByRole("alert")).toHaveText(
        "Un autre onglet a enregistré ce code entre-temps : choisissez la version à garder.",
    );
    await expect(editor(page)).toHaveAccessibleDescription(/Brouillon non enregistré\.$/);
    await expect(page.getByLabel("Version enregistrée")).toContainText(theirs);
    await expect(editor(page)).toHaveText(mine);
    await expectAccessible(page);

    await page.getByRole("button", { name: "Garder ma version" }).click();
    await saved(page);
    await expect(page.getByLabel("Version enregistrée")).toHaveCount(0);
    await other.reload();
    await openSum(other);
    await expect(other.getByLabel("Code Python")).toHaveText(mine);
});

test("taking the saved version replaces the editor's", async ({ context, page, student }) => {
    await signIn(page, student);
    await openSum(page);
    await opened(page);
    const other = await context.newPage();
    await other.goto("/?space=log200-a26");
    await openSum(other);
    const theirs = `print("kept ${Date.now()}")\n`;
    await other.getByLabel("Code Python").fill(theirs);
    await saved(other);

    await editor(page).fill("print('dropped')\n");
    await page.getByRole("button", { name: "Prendre la version enregistrée" }).click();
    await expect(editor(page)).toHaveText(theirs);
    await saved(page);
});

test("the session survives a reload and ends on sign-out", async ({ page, student }) => {
    await signIn(page, student);
    await page.reload();
    await expect(page.getByRole("list", { name: "Activités" })).toBeVisible();

    await page.getByRole("button", { name: "Se déconnecter" }).click();
    await expect(page.getByRole("button", { name: "Se connecter" })).toBeVisible();
    await page.reload();
    await expect(page.getByRole("button", { name: "Se connecter" })).toBeVisible();
});

test("the chosen theme is kept on the account, shown before the page runs, and dropped on sign-out", async ({ page, student }) => {
    const root = page.locator("html");
    const chooseTheme = (theme) =>
        page.request.put("/api/preferences/theme", { data: JSON.stringify(theme), headers: { "Content-Type": "application/json" } });
    const saved = (theme) =>
        page.waitForResponse((response) => response.url().endsWith("/api/preferences/theme") && response.request().postData() === JSON.stringify(theme));

    await signIn(page, student);
    // Whatever an earlier run left on the account
    await chooseTheme("system");
    await page.reload();
    await page.getByRole("button", { name: "Thème : système" }).click();
    await expect(root).toHaveAttribute("data-theme", "light");
    await Promise.all([saved("dark"), page.getByRole("button", { name: "Thème : clair" }).click()]);
    await expect(root).toHaveAttribute("data-theme", "dark");

    // Without the page's own request, only theme.js and the cookie can apply it
    await page.route("**/api/preferences", (route) => route.abort());
    await page.reload();
    await expect(root).toHaveAttribute("data-theme", "dark");
    await page.unroute("**/api/preferences");

    await page.getByRole("button", { name: "Se déconnecter" }).click();
    await expect(page.getByRole("button", { name: "Se connecter" })).toBeVisible();
    await expect(root).not.toHaveAttribute("data-theme");
    await page.reload();
    await expect(root).not.toHaveAttribute("data-theme");

    await signIn(page, student);
    await expect(root).toHaveAttribute("data-theme", "dark");
    await expect(page.getByRole("button", { name: "Thème : sombre" })).toBeVisible();
    await chooseTheme("system");
});
