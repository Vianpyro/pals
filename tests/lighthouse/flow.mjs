// Measures every screen of the demo page, as a student then as the staff: the cold load of the sign-in
// page, signing in, the catalog, an activity, its exercise, a submission up to its verdict, then the
// staff's catalog and an activity's results while grades arrive. A Lighthouse user flow rather than page
// loads: the page is one document, and what moves does so after an action, not on load.
// Run by run.sh, which builds the demo and names the browser.
//
// Environment: LH_PROFILE (budgets.mjs, laptop by default), LH_RUNS (3), LH_OUT (where the reports
// go), LH_SITE (the built demo), CHROME_PATH (the browser, required).
import { appendFile, mkdir, mkdtemp, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { setTimeout } from "node:timers/promises";
import { desktopConfig, startFlow } from "lighthouse";
import puppeteer from "puppeteer-core";
import { budgets, PROFILES, THROTTLING } from "./budgets.mjs";
import { annotations, judge, measure, median, report } from "./evaluate.mjs";
import { serve } from "./serve.mjs";

const env = process.env;
const name = env.LH_PROFILE || "laptop";
const screen = PROFILES[name];
const runs = Number(env.LH_RUNS || 3);
// A fresh folder of our own by default: a fixed name in the shared temporary folder could be planted
const out = env.LH_OUT || (await mkdtemp(join(tmpdir(), "lighthouse-")));
const site = env.LH_SITE || "apps/web/dist-demo";

if (!screen) fail(`unknown LH_PROFILE "${name}"; expected one of ${Object.keys(PROFILES).join(", ")}`);
if (!Number.isInteger(runs) || runs < 1) fail(`LH_RUNS must be a positive integer, got "${env.LH_RUNS}"`);
if (!env.CHROME_PATH) fail("CHROME_PATH must name a Chrome or Chromium");

// The demo's own accounts, printed on the page itself (apps/web/vite.demo.config.js)
const PASSWORD = "pals-dev";
// The one course of the demo (apps/web/demo/instance.ts)
const COURSE = "Structures de données et algorithmes";
const SOLUTION = "import sys\nprint(sum(map(int, sys.stdin.read().split())))\n";
// Pyodide comes from its CDN, then starts on a slowed processor
const VERDICT_MS = 120_000;
// Until then Lighthouse blames its own screen emulation for a shift, even one a click asked for
const EMULATED_MS = 500;
// By accessible name and role, as the e2e journeys find them
const aria = (label, role) => `::-p-aria([name="${label}"][role="${role}"])`;

const { formFactor, ...size } = screen;
const settings = {
    formFactor,
    screenEmulation: { ...size, mobile: formFactor === "mobile", disabled: false },
    throttlingMethod: "devtools",
    throttling: THROTTLING,
};
// Lighthouse refuses accessibility in a timespan. No SEO: nothing here is meant to be indexed.
const whole = { onlyCategories: ["performance", "accessibility", "best-practices"] };
const action = { onlyCategories: ["performance", "best-practices"] };

await mkdir(out, { recursive: true });
const server = await serve(site, "/demo/");
try {
    const measured = [];
    for (let run = 1; run <= runs; run++) {
        const started = Date.now();
        const { flowResult, html } = await journey(server.url);
        await writeFile(join(out, `${name}-${run}.html`), html);
        await writeFile(join(out, `${name}-${run}.json`), JSON.stringify(flowResult));
        measured.push(measure(flowResult));
        console.log(`run ${run}/${runs}: ${Math.round((Date.now() - started) / 1000)} s`);
    }

    const rows = judge(median(measured), budgets(name));
    const text = report(name, screen, runs, rows);
    console.log(`\n${text}`);
    if (env.GITHUB_ACTIONS) for (const line of annotations(name, rows)) console.log(line);
    if (env.GITHUB_STEP_SUMMARY) await appendFile(env.GITHUB_STEP_SUMMARY, text);
    console.log(`Reports: ${out}`);
    process.exitCode = rows.some((row) => !row.ok && row.level === "error") ? 1 : 0;
} finally {
    await server.close();
}

/** A student's way through the demo then the staff's, in a browser of its own: nothing cached from a run before. */
async function journey(url) {
    const browser = await puppeteer.launch({
        executablePath: env.CHROME_PATH,
        // French: the page's main language, and a chunk of its own that English does not load.
        // --accept-lang, not --lang: headless Chrome ignores --lang and says en-US.
        // No sandbox, as Playwright launches the same Chromium: the runner's AppArmor and the dev
        // container refuse it the user namespaces it needs. The only page it opens is our own.
        args: ["--accept-lang=fr-CA,fr", "--no-sandbox"],
        defaultViewport: null,
    });
    try {
        const page = await browser.newPage();
        const flow = await startFlow(page, { name: `PALS demo, ${name}`, config: formFactor === "desktop" ? desktopConfig : undefined, flags: settings });

        await flow.navigate(url, { ...whole, name: "Sign-in page" });

        const click = (name) => page.locator(aria(name, "button")).click();
        const signIn = async (account) => {
            await page.locator(aria("Identifiant", "textbox")).fill(account);
            await page.locator(aria("Mot de passe", "textbox")).fill(PASSWORD);
            await click("Se connecter");
            await page.locator(aria("Mes cours", "list")).wait();
        };
        const openCourse = async () => {
            await click(COURSE);
            await page.locator(aria("Activités", "list")).wait();
        };
        /** What someone does, measured as it happens, then the screen it leads to */
        const step = async (did, screen, act) => {
            await flow.startTimespan({ ...action, name: did });
            await setTimeout(EMULATED_MS);
            await act();
            await page.waitForNetworkIdle({ idleTime: 500 });
            await flow.endTimespan();
            await flow.snapshot({ ...whole, name: screen });
        };

        await step("Sign in", "Home", () => signIn("etudiant1"));
        await step("Open a course", "Catalog", openCourse);
        await step("Open an activity", "Activity", async () => {
            await click("Somme");
            await page.locator(aria("Somme de deux entiers", "button")).wait();
        });
        await step("Open an exercise", "Exercise", async () => {
            await click("Somme de deux entiers");
            // Editable once the exercise and the student's draft have arrived
            await page.locator(aria("Code Python", "textbox")).wait();
        });
        await step("Submit a program", "Verdict", async () => {
            await page.locator(aria("Code Python", "textbox")).click();
            // At once: fill() types with no pause, faster than the editor follows on Android
            await page.keyboard.sendCharacter(SOLUTION);
            await click("Soumettre");
            await page.locator("::-p-text(Réussi : tous les tests passent.)").setTimeout(VERDICT_MS).wait();
        });
        await step("Sign in as staff", "Staff's home", async () => {
            await click("Se déconnecter");
            await signIn("coordonnateur1");
        });
        await step("Open the course as staff", "Staff's catalog", openCourse);
        await step("Read results", "Results", async () => {
            await click("Résultats de Quiz 1");
            // A grade that arrives must not move the table either
            await page.locator("::-p-text(ligne a changé à)").wait();
        });

        return { flowResult: await flow.createFlowResult(), html: await flow.generateReport() };
    } finally {
        await browser.close();
    }
}

/** @param {string} message @returns {never} */
function fail(message) {
    console.error(`flow.mjs: ${message}`);
    process.exit(2);
}
