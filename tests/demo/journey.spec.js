// The student's journey in the demo, on the real components with Python running in the browser.
import { readFileSync } from "node:fs";
import { cases, COURSE, expect, expectAccessible, openHistory, test, verdict as verdictOf } from "../e2e/fixtures.js";

// Pyodide is downloaded by each new browser context, and a timed-out run reloads it
const VERDICT = { timeout: 120_000 };
const SOLUTION = "import sys\nprint(sum(map(int, sys.stdin.read().split())))\n";

const conformance = (file) => readFileSync(`packs/languages/python/conformance/${file}`, "utf-8");
const editor = (page) => page.getByLabel("Code Python");

// Relative to the subfolder the demo is served from, as on GitHub Pages
async function signIn(page) {
    await page.goto("./");
    await signInHere(page);
}

async function signInHere(page) {
    await page.getByLabel("Identifiant").fill("etudiant1");
    await page.getByLabel("Mot de passe").fill("pals-dev");
    await page.getByRole("button", { name: "Se connecter" }).click();
    await expect(page.getByRole("contentinfo").getByRole("status")).toHaveText(/^Bonjour, /);
    await openCourse(page);
}

async function openCourse(page) {
    await page.getByRole("list", { name: "Mes cours" }).getByRole("button", { name: COURSE.title }).click();
    await expect(page.getByRole("list", { name: "Activités" })).toBeVisible();
}

async function openSum(page) {
    await page.getByRole("button", { name: "Somme" }).click();
    await page.getByRole("list", { name: "Somme" }).getByRole("button", { name: "Somme de deux entiers" }).click();
    await expect(page.getByText("Lire deux entiers sur une ligne")).toBeVisible();
    await expect(editor(page)).toBeVisible();
}

test("the page says it is a demo, gives its accounts and is accessible", async ({ page }) => {
    await page.goto("./");
    for (const account of ["etudiant1", "auxiliaire1", "enseignant1", "coordonnateur1"])
        await expect(page.getByRole("complementary")).toContainText(`(${account})`);
    await expect(page.getByRole("complementary")).toContainText("pals-dev");
    await expect(page.getByRole("complementary")).toContainText("pas sur le juge");
    await expect(page.getByRole("button", { name: "Se connecter" })).toBeVisible();
    await expectAccessible(page);
});

test("the band stays closed for the session, and comes back when it ends", async ({ context, page }) => {
    const band = page.getByRole("complementary");
    const close = () => page.getByRole("button", { name: "Fermer la présentation de la démo" }).click();
    await page.goto("./");
    await close();
    await expect(band).toBeHidden();
    await signInHere(page);
    await page.reload();
    await expect(page.getByRole("button", { name: "Se déconnecter" })).toBeVisible();
    await expect(band).toBeHidden();

    await page.getByRole("button", { name: "Se déconnecter" }).click();
    await expect(band).toBeVisible();

    await close();
    await page.reload();
    await expect(band).toBeVisible();

    // A sign-out from another tab shows on the next request
    await signInHere(page);
    await close();
    const other = await context.newPage();
    await other.goto("./");
    await other.getByRole("button", { name: "Se déconnecter" }).click();
    await expect(band).toBeHidden();
    await page.getByRole("button", { name: "Somme" }).click();
    await expect(page.getByRole("button", { name: "Se connecter" })).toBeVisible();
    await expect(band).toBeVisible();
});

test("a wrong password is refused", async ({ page }) => {
    await page.goto("./");
    await page.getByLabel("Identifiant").fill("etudiant1");
    await page.getByLabel("Mot de passe").fill("not-the-password");
    await page.getByRole("button", { name: "Se connecter" }).click();
    await expect(page.getByRole("alert")).toHaveText("Identifiant ou mot de passe refusé.");
    await expect(page.getByLabel("Mot de passe")).toBeFocused();
    await expect(page.getByLabel("Mot de passe")).toHaveAttribute("aria-invalid", "true");
});

test("a correct program passes in the browser, with no call to a server", async ({ page }) => {
    test.slow();
    const calls = [];
    page.on("request", (request) => {
        if (request.url().includes("/api/")) calls.push(request.url());
    });
    await signIn(page);
    await openSum(page);

    await editor(page).fill(SOLUTION);
    await page.getByRole("button", { name: "Soumettre" }).click();

    await expect(verdictOf(page)).toHaveText("Réussi : tous les tests passent.", VERDICT);
    await expect((await openHistory(page)).first()).toContainText("Réussi");
    expect(calls).toEqual([]);
    await expectAccessible(page);
});

test("each visible test shows its input, the expected output and what the program printed, and no hidden one", async ({ page }) => {
    test.slow();
    await signIn(page);
    await openSum(page);

    await editor(page).fill("print(8)\n");
    await page.getByRole("button", { name: "Soumettre" }).click();

    // sum has two visible cases, 3 5 gives 8 and -3 -5 gives -8
    const tests = cases(page);
    await expect(tests).toHaveText(["Deux entiers positifs : réussi", "Deux entiers négatifs : mauvaise réponse"], VERDICT);
    const shown = page.getByRole("definition");
    await expect(shown).toHaveText(["-3 -5", "-8", "8"]);
    await tests.nth(1).press("ArrowLeft");
    await expect(tests.nth(0)).toBeFocused();
    await expect(shown).toHaveText(["3 5", "8", "8"]);
    await expect(verdictOf(page)).toHaveText("Échoué : au moins un test ne passe pas.", VERDICT);
    await expect(tests).toHaveCount(2);
    await expectAccessible(page);
});

test("the Python pack's conformance programs get the judge's verdicts", async ({ page }) => {
    test.slow();
    await signIn(page);
    await openSum(page);

    const programs = [
        ["wrong-answer/zero.py", "Échoué"],
        ["crashed/exception.py", "Échoué"],
        ["crashed/syntax-error.py", "Échoué"],
        ["timed-out/endless.py", "Échoué"],
        // Runs on the worker that replaced the timed-out one
        ["passed/sum.py", "Réussi"],
    ];
    for (const [index, [file, verdict]] of programs.entries()) {
        await editor(page).fill(conformance(file));
        await page.getByRole("button", { name: "Soumettre" }).click();
        const history = await openHistory(page);
        await expect(history).toHaveCount(index + 1);
        await expect(history.first(), file).toContainText(verdict, VERDICT);
    }
});

test("a program runs as its own process would", async ({ page }) => {
    test.slow();
    await signIn(page);
    await openSum(page);

    const programs = [
        ["import sys\na, b = sys.stdin.buffer.read().split()\nsys.stdout.buffer.write(b'%d\\n' % (int(a) + int(b)))\n", "Réussi"],
        ["import sys\nprint(sum(map(int, input().split())))\nsys.exit(0)\n", "Réussi"],
        ["import sys\nprint(sum(map(int, input().split())))\nsys.exit(1)\n", "Échoué"],
        // Passes only if the previous program's globals are gone
        ["leak = 1\n" + SOLUTION, "Réussi"],
        ["if 'leak' in globals(): raise SystemExit(1)\n" + SOLUTION, "Réussi"],
    ];
    for (const [index, [source, verdict]] of programs.entries()) {
        await editor(page).fill(source);
        await page.getByRole("button", { name: "Soumettre" }).click();
        const history = await openHistory(page);
        await expect(history).toHaveCount(index + 1);
        await expect(history.first(), source).toContainText(verdict, VERDICT);
    }
});

test("the session and the draft are found again after a reload", async ({ page }) => {
    await signIn(page);
    await openSum(page);
    await editor(page).fill("print('kept')\n");
    await expect(editor(page)).toHaveAccessibleDescription(/Brouillon enregistré\.$/);

    await page.reload();
    await openSum(page);
    await expect(editor(page)).toHaveText("print('kept')\n");
});

test("a draft saved from another tab meanwhile lets the student choose", async ({ context, page }) => {
    await signIn(page);
    await openSum(page);
    const other = await context.newPage();
    await other.goto("./?space=log200-a26");
    await openSum(other);

    await other.getByLabel("Code Python").fill("print('theirs')\n");
    await expect(other.getByLabel("Code Python")).toHaveAccessibleDescription(/Brouillon enregistré\.$/);
    await editor(page).fill("print('mine')\n");

    await expect(page.getByLabel("Version enregistrée")).toContainText("print('theirs')");
    await expect(editor(page)).toHaveText("print('mine')\n");
});

// demo/classroom.ts has 12 students in each of three groups, scoped by role as the API does
for (const [role, groups, count] of [
    ["Auxiliaire d'enseignement", ["g01"], 12],
    ["Enseignant", ["g02"], 12],
    ["Coordonnateur", ["g01", "g02", "g03"], 36],
]) {
    test(`a link opens the demo as ${role}, who reads the results of ${groups.join(", ")}`, async ({ page }) => {
        await page.goto("./");
        await page.getByRole("link", { name: role, exact: true }).click();
        await openCourse(page);
        await page.getByRole("button", { name: "Résultats de Quiz 1" }).click();
        const table = page.getByRole("table", { name: "Résultats : Quiz 1" });
        await expect(table.getByRole("rowheader")).toHaveCount(count);
        const shown = await table.getByRole("row").locator("td:nth-child(2)").allTextContents();
        expect([...new Set(shown.map((group) => group.trim()))].sort()).toEqual(groups);
        await expectAccessible(page);
        await expect(page.getByText(/ligne a changé à/)).toBeVisible({ timeout: 40_000 });
    });
}

test("a link opens the demo as the student, with no way to the results", async ({ page }) => {
    await page.goto("./");
    await page.getByRole("link", { name: "Étudiant", exact: true }).click();
    await openCourse(page);
    await expect(page.getByRole("list", { name: "Activités" }).getByRole("button", { name: "Quiz 1" })).toBeDisabled();
    await expect(page.getByRole("button", { name: /^Résultats/ })).toHaveCount(0);

    // The link signs in only once, since the address no longer carries it
    await page.getByRole("button", { name: "Se déconnecter" }).click();
    await page.reload();
    await expect(page.getByRole("button", { name: "Se connecter" })).toBeVisible();
});

test("signing out ends the session", async ({ page }) => {
    await signIn(page);
    await page.getByRole("button", { name: "Se déconnecter" }).click();
    await page.reload();
    await expect(page.getByRole("button", { name: "Se connecter" })).toBeVisible();
});
