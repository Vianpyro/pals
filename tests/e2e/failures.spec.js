// What the student sees when the server fails, simulated: these are hard to cause on the real stack.
// The page itself still comes from nginx, with its CSP.
import { expect, test, verdict } from "./fixtures.js";

const CATALOG = "**/api/spaces/log200-a26/activities";
const EXERCISE = `${CATALOG}/sum/exercises/sum`;
const DRAFT = `${EXERCISE}/draft`;

// A signed-in student with the sum exercise open, every API answer simulated
async function openSumWithFakeApi(page) {
    await page.route("**/api/**", (route) => route.fulfill({ status: 401 }));
    await page.route(CATALOG, (route) => route.fulfill({ json: [{ id: "sum", title: "Somme", open: true, opens_at: null, closes_at: null }] }));
    await page.route(`${CATALOG}/sum`, (route) => route.fulfill({ json: ["sum"] }));
    await page.route(`${EXERCISE}/statement`, (route) => route.fulfill({ body: "Lire deux entiers." }));
    await page.route(`${EXERCISE}/cases`, (route) => route.fulfill({ json: [] }));
    await page.route(`${EXERCISE}/submissions`, (route) => route.fulfill({ json: [] }));
    await page.route(DRAFT, (route) =>
        route.fulfill({ json: route.request().method() === "GET" ? { revision: 0, work: null } : { revision: 1 } }),
    );
    await page.goto("/");
    await page.getByRole("button", { name: "Somme" }).click();
    await page.getByRole("button", { name: "sum" }).click();
    await expect(page.getByText("Lire deux entiers.")).toBeVisible();
}

test("a draft the server cannot take says so, and is saved once it answers again", async ({ page }) => {
    await openSumWithFakeApi(page);
    const editor = page.getByLabel("Code Python");
    await page.route(DRAFT, (route) => (route.request().method() === "PUT" ? route.abort("connectionrefused") : route.fallback()));
    await editor.fill("print(1)");
    await expect(editor).toHaveAccessibleDescription("Brouillon non enregistré.");
    await expect(page.getByRole("alert")).toHaveText("Serveur injoignable.");

    await page.unroute(DRAFT);
    await page.route(DRAFT, (route) => route.fulfill({ json: { revision: 1 } }));
    await editor.fill("print(12)");
    await expect(editor).toHaveAccessibleDescription("Brouillon enregistré.");
    await expect(page.getByRole("alert")).toHaveCount(0);
});

test("the API starting up is explained", async ({ page }) => {
    await page.route(CATALOG, (route) => route.fulfill({ status: 502 }));
    await page.goto("/");
    await expect(page.getByRole("alert")).toHaveText("Le serveur démarre ou ne répond pas : réessayez dans un instant.");
});

test("an unreachable server is explained, and the course read again once it answers", async ({ page }) => {
    await page.route(CATALOG, (route) => route.abort("connectionrefused"));
    await page.goto("/");
    await expect(page.getByRole("alert")).toHaveText("Serveur injoignable.");

    await page.unroute(CATALOG);
    await page.route(CATALOG, (route) => route.fulfill({ json: [{ id: "sum", title: "Somme", open: true, opens_at: null, closes_at: null }] }));
    await page.getByRole("button", { name: "Réessayer" }).click();
    await expect(page.getByRole("list", { name: "Activités" }).getByRole("button", { name: "Somme" })).toBeVisible();
});

test("a refused submission says why and lets the student submit again", async ({ page }) => {
    await openSumWithFakeApi(page);
    await page.route("**/api/submissions", (route) => route.fulfill({ status: 422 }));
    await page.getByLabel("Code Python").fill("x");
    await page.getByRole("button", { name: "Soumettre" }).click();
    await expect(page.getByRole("alert")).toHaveText("Le code est vide ou dépasse 1 Mio.");
    await expect(page.getByRole("button", { name: "Soumettre" })).toBeEnabled();
});

test("an expired session sends the student back to sign in", async ({ page }) => {
    await openSumWithFakeApi(page);
    await page.route("**/api/submissions", (route) => route.fulfill({ status: 401 }));
    await page.getByLabel("Code Python").fill("x");
    await page.getByRole("button", { name: "Soumettre" }).click();
    await expect(page.getByRole("alert")).toHaveText("Session expirée : reconnectez-vous.");
    await expect(page.getByRole("button", { name: "Se connecter" })).toBeVisible();
});

test("a submission the server took shows its state, even with no history to read", async ({ page }) => {
    await openSumWithFakeApi(page);
    await page.route(`${EXERCISE}/submissions`, (route) => route.fulfill({ status: 500 }));
    await page.route("**/api/submissions", (route) => route.fulfill({ status: 202, json: { id: "0197-run" } }));
    await page.route("**/api/submissions/0197-run", (route) => route.fulfill({ json: { state: "done", passed: true } }));
    await page.getByLabel("Code Python").fill("x");
    await page.getByLabel("Code Python").press("Control+Enter");
    await expect(page.getByRole("alert")).toHaveText("Historique indisponible (erreur 500).");
    await expect(verdict(page)).toHaveText("Réussi : tous les tests passent.");
    await expect(page.getByRole("list", { name: "Vos soumissions" }).getByRole("listitem")).toHaveCount(1);
});

test("a screen slow to come shows its frame, and gives way to a later choice", async ({ page }) => {
    await page.route("**/api/**", (route) => route.fulfill({ status: 401 }));
    await page.route(CATALOG, (route) => route.fulfill({ json: [{ id: "sum", title: "Somme", open: true, opens_at: null, closes_at: null }] }));
    let answer;
    const held = new Promise((resolve) => (answer = resolve));
    await page.route(`${CATALOG}/sum`, async (route) => {
        await held;
        await route.fulfill({ json: ["sum"] });
    });
    await page.goto("/");
    await page.getByRole("button", { name: "Somme" }).click();
    await expect(page.getByText("Chargement…")).toBeAttached();

    await page.getByRole("navigation").getByText("Activités").click();
    const late = page.waitForResponse("**/activities/sum");
    answer();
    await late;
    await expect(page.getByRole("list", { name: "Activités" })).toBeVisible();
    await expect(page.getByRole("heading", { name: "Somme" })).toHaveCount(0);
});

test("the divider moves by keyboard, by click and by drag, within its limits", async ({ page }) => {
    await page.emulateMedia({ reducedMotion: "reduce" });
    await openSumWithFakeApi(page);
    const divider = page.getByRole("separator", { name: "Largeur de l'énoncé" });
    const width = async () => (await page.getByRole("region", { name: "sum" }).locator("..").boundingBox()).width;
    await expect(divider).toHaveAttribute("aria-valuenow", "42");
    await divider.press("End");
    await expect(divider).toHaveAttribute("aria-valuenow", "60");
    const widest = await width();
    await divider.click();
    await expect(divider).toHaveAttribute("aria-valuenow", "30");
    expect(await width()).toBeLessThan(widest);

    const { x, y, width: thickness } = await divider.boundingBox();
    await page.mouse.move(x + thickness / 2, y + 50);
    await page.mouse.down();
    await page.mouse.move(5, y + 50, { steps: 4 });
    await page.mouse.up();
    await expect(divider).toHaveAttribute("aria-valuenow", "25");
});
