import AxeBuilder from "@axe-core/playwright";
import { test as base, expect } from "@playwright/test";

export { expect };

export const test = base.extend({
    // Set per browser in playwright.config.js
    student: ["etudiant1", { option: true }],

    // Fails any test whose page broke the CSP. Only nginx sends it, so a style or script the
    // production build injects would otherwise break unseen under SEB (spec D12, D25).
    page: async ({ page }, use) => {
        await page.addInitScript(() => {
            window.cspViolations = [];
            document.addEventListener("securitypolicyviolation", (event) => {
                const violation = `${event.violatedDirective} ${event.blockedURI}`;
                // Playwright's own, to hide the caret
                if (window.takingScreenshot && violation === "style-src-elem inline") return;
                // The browser's own, which keeps a colour when coloured code is typed over and the editor redraws the line.
                // A script that sets a style is named in sourceFile.
                if (violation === "style-src-attr inline" && !event.sourceFile) return;
                window.cspViolations.push(violation);
            });
        });
        await use(page);
        expect(await page.evaluate(() => window.cspViolations), "CSP violations").toEqual([]);
    },
});

const WCAG_22_AA = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"];

async function inBothThemes(page, check) {
    // A theme chosen on the account would win over the browser's, and one theme be checked twice
    await expect(page.locator("html")).not.toHaveAttribute("data-theme");
    // Light last, because the tests run in it
    for (const colorScheme of ["dark", "light"]) {
        await page.emulateMedia({ colorScheme });
        // Halfway through a fade, the colours are neither theme's
        await page.evaluate(() => Promise.allSettled(document.getAnimations().map((animation) => animation.finished)));
        await check(colorScheme);
    }
}

// WCAG 2.2 AA on what the page shows now (ADR-0055)
export const expectAccessible = (page) =>
    inBothThemes(page, async (theme) => {
        const { violations } = await new AxeBuilder({ page }).withTags(WCAG_22_AA).analyze();
        const found = violations.map(({ id, help, nodes }) => `${id}: ${help} (${nodes.map(({ target }) => target).join(", ")})`);
        expect(found, `${theme} theme`).toEqual([]);
    });

/** The page as last reviewed (tests/e2e/baselines), one picture per screenful because a full-page one drops a phone's touch styles */
export async function expectBaseline(page, name) {
    // Off the last thing clicked, or it would stay highlighted
    await page.mouse.move(0, 0);
    await page.evaluate(() => {
        window.takingScreenshot = true;
        // The CSP refuses Playwright's style that hides it
        document.documentElement.style.caretColor = "transparent";
        return document.fonts.ready;
    });
    await inBothThemes(page, async (theme) => {
        const screenfuls = await page.evaluate(() => Math.ceil(document.documentElement.scrollHeight / innerHeight));
        for (let index = 0; index < screenfuls; index++) {
            await page.evaluate((index) => scrollTo(0, index * innerHeight), index);
            await expect(page).toHaveScreenshot(`${name}-${theme}-${index + 1}.png`);
        }
    });
}

// The space .devcontainer/demo.sh creates, which the demo plays too
export const COURSE = { id: "log200-a26", course: "log200", term: "a26", title: "Structures de données et algorithmes" };

// The development accounts of .devcontainer/ldap, signed in from the home page and on into the course
export async function signIn(page, student) {
    await page.goto("/");
    await page.getByLabel("Identifiant").fill(student);
    await page.getByLabel("Mot de passe").fill("pals-dev");
    await page.getByRole("button", { name: "Se connecter" }).click();
    await expect(page.getByRole("contentinfo").getByRole("status")).toHaveText(/^Bonjour, /);
    await page.getByRole("list", { name: "Mes cours" }).getByRole("button", { name: COURSE.title }).click();
    await expect(page.getByRole("list", { name: "Activités" })).toBeVisible();
}

const drawer = (page) => page.getByRole("region", { name: "Résultats", exact: true });

export const verdict = (page) => drawer(page).getByRole("status");

export const cases = (page) => page.getByRole("tablist", { name: "Tests visibles de la dernière soumission" }).getByRole("tab");

/** Folded beside the code, the results have no tab to click */
async function openTab(page, name) {
    const toggle = drawer(page).getByRole("button", { name: "Afficher les résultats" });
    if ((await toggle.getAttribute("aria-expanded")) === "false") await toggle.click();
    await drawer(page).getByRole("tab", { name }).click();
}

export const openLatest = (page) => openTab(page, "Dernière soumission");

export async function openHistory(page) {
    await openTab(page, "Vos soumissions");
    return page.getByRole("list", { name: "Vos soumissions" }).getByRole("listitem");
}
