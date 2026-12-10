// The staff's side of an activity: who may read its results reaches them from the catalog, a student
// never sees the way in (ADR-0049). enseignant1 owns the space (.devcontainer/demo.sh).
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

test("a student has no way to the results", async ({ page, student }) => {
    await signIn(page, student);
    await expect(page.getByRole("list", { name: "Activités" }).getByRole("button", { name: "Somme" })).toBeVisible();
    await expect(page.getByRole("button", { name: /^Résultats/ })).toHaveCount(0);
});
