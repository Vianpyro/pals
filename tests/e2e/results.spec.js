// The staff's side of an activity. Whoever may read its results reaches them from the catalog, and a
// student never sees the way in (ADR-0049). enseignant1 owns the space (.devcontainer/demo.sh).
import { expect, expectAccessible, signIn, test } from "./fixtures.js";

test("the staff reads an activity's results, accessibly", async ({ page }) => {
    await signIn(page, "enseignant1");
    await page.getByRole("button", { name: "Résultats de Somme" }).click();

    const table = page.getByRole("table", { name: "Résultats : Somme" });
    await expect(table.getByRole("rowheader", { name: "etudiant1" })).toBeVisible();
    await expect(table.getByRole("rowheader", { name: "enseignant1" })).toHaveCount(0);
    await expect(page.getByRole("link", { name: "Télécharger les notes (CSV)" })).toHaveAttribute(
        "href",
        "/api/spaces/log200-a26/activities/sum/results.csv",
    );
    await expectAccessible(page);
});

// Simulated grades, because real ones only change once an activity closes and its finals are judged
const RESULTS = "**/api/spaces/log200-a26/activities/sum/results";
const REFRESH = { timeout: 10_000 }; // a read every 5 s (apps/web/src/lib/follow.ts)

const students = (count) =>
    Array.from({ length: count }, (_, index) => ({ kind: "member", provider: "ets", subject: `etudiant${index + 1}`, name: null, email: null, group: "g01", status: "graded", grade: index }));

async function openResults(page, answer) {
    await page.route(RESULTS, (route) => route.fulfill(answer()));
    await signIn(page, "enseignant1");
    await page.getByRole("button", { name: "Résultats de Somme" }).click();
    return page.getByRole("table", { name: "Résultats : Somme" });
}

test("a column's header sorts the table, and turns it around", async ({ page }) => {
    const rows = [
        { kind: "member", provider: "ets", subject: "etudiant10", name: null, email: null, group: null, status: "graded", grade: 100 },
        { kind: "member", provider: "ets", subject: "etudiant2", name: null, email: null, group: "g01", status: "graded", grade: 50 },
        { kind: "member", provider: "ets", subject: "etudiant1", name: null, email: null, group: "g01", status: "absent" },
    ];
    const table = await openResults(page, () => ({ json: rows }));
    const accounts = table.getByRole("rowheader");
    const header = (name) => table.getByRole("columnheader", { name });
    await expect(accounts).toHaveText(["etudiant1", "etudiant2", "etudiant10"]);
    await expect(header("Compte")).toHaveAttribute("aria-sort", "ascending");

    const grade = header("Note").getByRole("button");
    await grade.click();
    await expect(accounts).toHaveText(["etudiant2", "etudiant10", "etudiant1"]);
    await expect(header("Note")).toHaveAttribute("aria-sort", "ascending");
    await expect(header("Compte")).not.toHaveAttribute("aria-sort");

    await grade.press("Enter");
    await expect(accounts).toHaveText(["etudiant10", "etudiant2", "etudiant1"]);
    await expect(header("Note")).toHaveAttribute("aria-sort", "descending");
    await expect(grade).toBeFocused();
    await expectAccessible(page);
});

test("a member reads by name, and someone not signed in yet by the email a roster gave", async ({ page }) => {
    const rows = [
        { kind: "member", provider: "vhome", subject: "x7f3", name: "Céline Dion", email: "celine@pals.ca", group: "g01", status: "graded", grade: 80 },
        { kind: "invited", provider: "vhome", email: "nouvelle@pals.ca", status: "not-joined" },
        { kind: "invited", provider: "vhome", email: "partage@pals.ca", status: "conflict" },
    ];
    const table = await openResults(page, () => ({ json: rows }));
    await expect(table.getByRole("rowheader")).toHaveText(["Céline Dion x7f3", "nouvelle@pals.ca", "partage@pals.ca"]);
    await expect(table.getByRole("row", { name: /nouvelle@pals\.ca/ })).toContainText("pas encore de connexion");
    await expect(table.getByRole("row", { name: /partage@pals\.ca/ })).toContainText("courriel de plusieurs comptes");
    await expectAccessible(page);
});

test("the header stays in view down a long class", async ({ page }) => {
    const table = await openResults(page, () => ({ json: students(120) }));
    await table.getByRole("rowheader", { name: "etudiant120" }).scrollIntoViewIfNeeded();
    await expect(table.getByRole("rowheader", { name: "etudiant1", exact: true })).not.toBeInViewport();
    const grade = table.getByRole("button", { name: "Note" });
    // Before the click, which would scroll to it
    await expect(grade).toBeInViewport({ ratio: 1 });
    // Refused if a row covered it
    await grade.click({ timeout: 2000 });
});

test("a grade that arrives is shown, told, and marked on its row only", async ({ page }) => {
    let rows = [
        { kind: "member", provider: "ets", subject: "etudiant1", name: null, email: null, group: "g01", status: "pending" },
        { kind: "member", provider: "ets", subject: "etudiant2", name: null, email: null, group: "g01", status: "pending" },
    ];
    const table = await openResults(page, () => ({ json: rows }));
    const row = (account) => table.getByRole("row", { name: account });
    await expect(row("etudiant1")).toContainText("en attente");

    rows = [{ kind: "member", provider: "ets", subject: "etudiant1", name: null, email: null, group: "g01", status: "graded", grade: 75 }, rows[1]];
    await expect(row("etudiant1")).toContainText("75 / 100", REFRESH);
    await expect(row("etudiant1")).toHaveAttribute("data-tint", "a");
    await expect(row("etudiant2")).toHaveAttribute("data-tint", "");
    await expect(page.getByText(/^1 ligne a changé à /)).toHaveAttribute("aria-live", "polite");
    await expectAccessible(page);
});

test("grades that can no longer be read say so, until they are again", async ({ page }) => {
    let answer = { json: students(2) };
    const table = await openResults(page, () => answer);
    await expect(table).toBeVisible();

    answer = { status: 502 };
    await expect(page.getByRole("alert")).toHaveText(/^Notes de .+ Le serveur démarre ou ne répond pas/, REFRESH);
    await expect(table.getByRole("rowheader")).toHaveCount(2);
    answer = { json: students(2) };
    await expect(page.getByRole("alert")).toHaveCount(0, REFRESH);
});

test("a session that ends under the results goes back to sign in", async ({ page }) => {
    let answer = { json: students(2) };
    await openResults(page, () => answer);
    answer = { status: 401 };
    await expect(page.getByRole("button", { name: "Se connecter" })).toBeVisible(REFRESH);
});

test("a student has no way to the results", async ({ page, student }) => {
    await signIn(page, student);
    await expect(page.getByRole("list", { name: "Activités" }).getByRole("button", { name: "Somme" })).toBeVisible();
    await expect(page.getByRole("button", { name: /^Résultats/ })).toHaveCount(0);
});
