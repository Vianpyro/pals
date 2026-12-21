// Every screen, each in one state, on simulated answers so it is the same on every run and for every account.
// The page itself still comes from nginx, with its CSP.
import { cases, COURSE, expect, openHistory, openLatest, verdict } from "./fixtures.js";

export const SPACES = "**/api/spaces";
export const CATALOG = "**/api/spaces/log200-a26/activities";
export const EXERCISE = `${CATALOG}/sum/exercises/sum`;
export const DRAFT = `${EXERCISE}/draft`;
const RESULTS = `${CATALOG}/sum/results`;
const PROVIDERS = "**/api/sessions/providers";
const ETS = { slug: "ets", label: "ÉTS" };
const VHOME = { slug: "vhome", label: "VHome" };

// As long as a real title, because it has to fit a phone's header and catalog
const TITLE = "Laboratoire 3 : somme de deux entiers relatifs";
const NAME = "Additionner deux entiers relatifs";
const SUM = { id: "sum", title: TITLE, open: true, access: "write", opens_at: null, closes_at: null };
const CASES = [
    { title: "Deux entiers positifs", input: "3 5\n", expected: "8\n" },
    { title: "Deux entiers négatifs", input: "-3 -5\n", expected: "-8\n" },
];

// Everything the grammar holds, and what must stay text
const STATEMENT = `Lire deux entiers. Un **mot important**, un *terme* et du code : \`int *p\`, dans \`#include <stdio.h>\`.
Le pointeur *a et le pointeur *b restent écrits ainsi, comme <salutation>.

## Contraintes

- chaque entier est au moins $-2^{62}$ et strictement inférieur à $2^{62}$ ;
- la sortie tient sur une ligne :
  1. le signe, s'il est négatif ;
  2. la valeur $\\lvert a + b \\rvert$, sans espace.

Les racines de $a x^2 + b x + c = 0$ sont $\\frac{-b \\pm \\sqrt{b^2 - 4ac}}{2a}$, en $O(n \\log n)$.

\`\`\`c
int somme(int a, int b)
{
    return a + b; /* un commentaire assez long pour dépasser la largeur du volet de l'énoncé, même sur un grand écran */
}
\`\`\`

### Exemples

| Appel | Résultat |
|---|---|
| \`printf("%d\\n", somme(3, 5));\` | \`8\` |
| \`printf("%d\\n", somme(-3, -5) || 0);\` | \`-8\`, le signe **compris** |
`;

export const KEPT = "a, b = map(int, input().split())\nprint(a + b)\n";

const run = (id, status) => ({ id, kind: "check", enqueued_at: "2026-09-14T13:30:00Z", ...status });
const output = (position, verdict, actual) => ({ run: "latest", position, kind: "output", verdict, actual, truncated: false });

const answer = (page, url, json) => page.route(url, (route) => route.fulfill({ json }));
const refuse = (page, url, status) => page.route(url, (route) => route.fulfill({ status }));
const never = (page, url) => page.route(url, () => {});

/** A signed-in student whose course holds the sum exercise. A route added after this one wins over it */
async function fakeApi(page) {
    await refuse(page, "**/api/**", 401);
    await answer(page, PROVIDERS, { directory: ETS, openid: [] });
    await answer(page, SPACES, [COURSE]);
    await answer(page, CATALOG, [SUM]);
    await answer(page, `${CATALOG}/sum`, [{ id: "sum", title: NAME }]);
    await page.route(`${EXERCISE}/statement`, (route) => route.fulfill({ body: "Lire deux entiers." }));
    await answer(page, `${EXERCISE}/cases`, CASES);
    await answer(page, `${EXERCISE}/submissions`, []);
    await page.route(DRAFT, (route) =>
        route.fulfill({ json: route.request().method() === "GET" ? { revision: 0, work: null } : { revision: 1 } }),
    );
}

async function openActivity(page) {
    await page.goto("/?space=log200-a26");
    await page.getByRole("button", { name: TITLE }).click();
}

async function openSum(page) {
    await openActivity(page);
    await page.getByRole("button", { name: NAME }).click();
    await expect(page.getByText("Lire deux entiers.")).toBeVisible();
}

export async function openSumWithFakeApi(page) {
    await fakeApi(page);
    await openSum(page);
}

/** What the event stream holds from now on. The page reads it on its next connection, 100 ms after the last */
export const tell = (page, events) =>
    page.route("**/api/events", (route) =>
        route.fulfill({
            contentType: "text/event-stream",
            body: `retry: 100\n\n${events.map(([type, data]) => `event: ${type}\ndata: ${JSON.stringify(data)}\n\n`).join("")}`,
        }),
    );

export async function openResults(page, grades) {
    await fakeApi(page);
    await answer(page, "**/api/spaces/log200-a26/capabilities", ["view_results"]);
    await answer(page, RESULTS, grades);
    await page.goto("/?space=log200-a26");
    await page.getByRole("button", { name: `Résultats de ${TITLE}` }).click();
    await expect(page.getByRole("heading", { name: `Résultats : ${TITLE}` })).toBeVisible();
}

export const giveResults = (page, grades) => answer(page, RESULTS, grades);

/** A submission of the sum exercise followed from the click to its verdict, one step of the stream at a time */
export async function passSum(page) {
    const waiting = run("latest", { state: "waiting" });
    const running = run("latest", { state: "running" });
    const done = run("latest", { state: "done", passed: true });
    const built = ["build", { run: "latest", outcome: "built", diagnostics: "", truncated: false }];
    const first = ["case", output(0, "passed", "8\n")];
    const second = ["case", output(1, "passed", "-8\n")];

    await fakeApi(page);
    await tell(page, []);
    await openSum(page);
    await answer(page, "**/api/submissions", { id: "latest" });
    await answer(page, `${EXERCISE}/submissions`, [waiting]);
    await page.getByLabel("Code Python").fill("print(8)");
    await page.getByRole("button", { name: "Soumettre" }).click();
    await expect(page.getByRole("list", { name: "Étapes de la correction" })).toBeVisible();
    await tell(page, [["run", running], built, first]);
    await expect(cases(page)).toHaveCount(1);
    await tell(page, [["run", done], built, first, second]);
    await expect(cases(page)).toHaveCount(2);
    await expect(verdict(page)).toHaveText("Réussi : tous les tests passent.");
}

async function openJudged(page, latest, events) {
    const older = [
        run("waiting", { state: "waiting" }),
        run("failed", { state: "failed" }),
        run("replaced", { state: "replaced" }),
        run("wrong", { state: "done", passed: false }),
        run("right", { state: "done", passed: true }),
    ];
    await fakeApi(page);
    await answer(page, `${EXERCISE}/submissions`, [latest, ...older]);
    await tell(page, [["run", latest], ...events]);
    await openSum(page);
    await expect(await openHistory(page)).toHaveCount(6);
    await openLatest(page);
}

const GRADES = [
    { kind: "member", provider: "ets", subject: "etudiant1", name: null, email: null, group: "g01", status: "graded", grade: 100 },
    { kind: "member", provider: "ets", subject: "etudiant2", name: null, email: null, group: "g01", status: "graded", grade: 62.5 },
    { kind: "member", provider: "ets", subject: "etudiant3", name: null, email: null, group: "g02", status: "pending" },
    { kind: "member", provider: "ets", subject: "etudiant4", name: null, email: null, group: "g02", status: "absent" },
    { kind: "member", provider: "ets", subject: "etudiant5", name: null, email: null, group: null, status: "ungraded" },
];

/** Each opens its screen and resolves once the screen shows what it has to */
export const SCREENS = {
    "sign-in": async (page) => {
        await refuse(page, "**/api/**", 401);
        await answer(page, PROVIDERS, { directory: ETS, openid: [] });
        await page.goto("/");
        await expect(page.getByRole("button", { name: "Se connecter" })).toBeVisible();
    },
    "sign-in-both": async (page) => {
        await refuse(page, "**/api/**", 401);
        await answer(page, PROVIDERS, { directory: ETS, openid: [VHOME] });
        await page.goto("/?sign-in=expired");
        await expect(page.getByRole("link", { name: "Se connecter avec VHome" })).toBeVisible();
        await expect(page.getByRole("alert")).toBeVisible();
    },
    "sign-in-openid": async (page) => {
        await refuse(page, "**/api/**", 401);
        await answer(page, PROVIDERS, { directory: null, openid: [VHOME, ETS] });
        await page.goto("/?sign-in=unavailable");
        await expect(page.getByRole("link", { name: "Se connecter avec ÉTS" })).toBeVisible();
        await expect(page.getByRole("alert")).toBeVisible();
    },
    "sign-in-refused": async (page) => {
        await SCREENS["sign-in"](page);
        await page.getByLabel("Identifiant").fill("etudiant1");
        await page.getByLabel("Mot de passe").fill("wrong");
        await page.getByRole("button", { name: "Se connecter" }).click();
        await expect(page.getByRole("alert")).toBeVisible();
    },
    unavailable: async (page) => {
        await refuse(page, "**/api/**", 502);
        await page.goto("/");
        await expect(page.getByRole("button", { name: "Réessayer" })).toBeVisible();
    },
    home: async (page) => {
        await fakeApi(page);
        await answer(page, SPACES, [
            COURSE,
            { id: "log121-a26", course: "log121", term: "a26", title: "Conception orientée objet, avec un titre assez long pour un téléphone" },
        ]);
        await page.goto("/");
        await expect(page.getByRole("button", { name: COURSE.title })).toBeVisible();
    },
    catalog: async (page) => {
        await fakeApi(page);
        await answer(page, "**/api/spaces/log200-a26/capabilities", ["view_results"]);
        await answer(page, CATALOG, [
            SUM,
            { id: "quiz", title: "Quiz 1", open: false, access: null, opens_at: "2099-01-15T14:00:00Z", closes_at: "2099-01-15T16:00:00Z" },
            { id: "lab", title: "Laboratoire 1", open: false, access: "read", opens_at: "2026-01-15T14:00:00Z", closes_at: "2026-01-15T16:00:00Z" },
            { id: "lab2", title: "Laboratoire 2", open: false, access: null, opens_at: "2026-01-22T14:00:00Z", closes_at: "2026-01-22T16:00:00Z" },
            { id: "exam", title: "Examen final", open: false, access: null, opens_at: null, closes_at: null },
        ]);
        await page.goto("/?space=log200-a26");
        await expect(page.getByRole("button", { name: `Résultats de ${TITLE}` })).toBeVisible();
    },
    activity: async (page) => {
        await fakeApi(page);
        await openActivity(page);
        await expect(page.getByRole("button", { name: NAME })).toBeVisible();
    },
    "loading-rows": async (page) => {
        await fakeApi(page);
        await never(page, `${CATALOG}/sum`);
        await openActivity(page);
        await expect(page.getByText("Chargement…")).toBeAttached();
    },
    "loading-panes": async (page) => {
        await fakeApi(page);
        await never(page, `${EXERCISE}/statement`);
        await openActivity(page);
        await page.getByRole("button", { name: NAME }).click();
        await expect(page.getByText("Chargement…")).toBeAttached();
    },
    exercise: async (page) => {
        await openSumWithFakeApi(page);
        await expect(page.getByLabel("Code Python")).toBeVisible();
    },
    "exercise-statement": async (page) => {
        await fakeApi(page);
        await page.route(`${EXERCISE}/statement`, (route) => route.fulfill({ body: STATEMENT }));
        await openSum(page);
        await expect(page.getByRole("table")).toBeVisible();
        await expect(page.getByLabel("Code Python")).toBeVisible();
    },
    "exercise-read-only": async (page) => {
        await fakeApi(page);
        await answer(page, CATALOG, [{ ...SUM, open: false, access: "read", opens_at: "2026-01-15T14:00:00Z", closes_at: "2026-01-15T16:00:00Z" }]);
        await answer(page, DRAFT, { revision: 3, work: { type: "code", language_pack: "python", files: [{ path: "main.py", source: KEPT }] } });
        await answer(page, `${EXERCISE}/submissions`, [run("latest", { state: "done", passed: true })]);
        await tell(page, [["run", run("latest", { state: "done", passed: true })]]);
        await openSum(page);
        await expect(page.getByText("print(a + b)")).toBeVisible();
    },
    "exercise-search": async (page) => {
        await SCREENS.exercise(page);
        await page.getByLabel("Code Python").fill("n = int(input())\nfor i in range(n):\n    print(n - i)  # N, puis n - 1\n");
        await page.getByLabel("Code Python").press("ControlOrMeta+f");
        await page.getByRole("button", { name: "Remplacer…" }).click();
        await page.getByRole("button", { name: "Mot entier" }).click();
        await page.getByRole("textbox", { name: "Rechercher" }).fill("n");
        await page.getByRole("textbox", { name: "Rechercher" }).press("Enter");
        await expect(page.getByRole("search").getByRole("status")).toHaveText(/^\d sur 5$/);
        await expect(page.getByText("Brouillon enregistré.")).toBeVisible();
    },
    "exercise-passed": async (page) => {
        await openJudged(page, run("latest", { state: "done", passed: true }), [
            ["case", output(0, "passed", "8\n")],
            ["case", output(1, "passed", "-8\n")],
        ]);
        await expect(cases(page)).toHaveCount(2);
    },
    "exercise-failed": async (page) => {
        await openJudged(page, run("latest", { state: "done", passed: false }), [
            ["build", { run: "latest", outcome: "built", diagnostics: "main.c:3: warning: unused variable", truncated: true }],
            ["case", output(0, "passed", "8\n")],
            ["case", output(1, "wrong-answer", "8\n")],
            ["case", output(2, "timed-out", "")],
            ["case", { run: "latest", position: 3, kind: "test", name: "adds", verdict: "failed", message: "expected 8, got 7" }],
        ]);
        await expect(cases(page)).toHaveCount(4);
    },
    "exercise-history": async (page) => {
        await openJudged(page, run("latest", { state: "done", passed: true }), []);
        await openHistory(page);
    },
    "exercise-focus": async (page) => {
        await SCREENS.exercise(page);
        const expand = page.getByRole("button", { name: "Agrandir le code" });
        // A phone has no pane to expand
        if (await expand.isVisible()) await expand.click();
    },
    "exercise-beside": async (page) => {
        await SCREENS["exercise-failed"](page);
        const expand = page.getByRole("button", { name: "Agrandir le code" });
        if (!(await expand.isVisible())) return;
        await expand.click();
        await openLatest(page);
    },
    "exercise-not-built": async (page) => {
        await openJudged(page, run("latest", { state: "done", passed: false }), [
            ["build", { run: "latest", outcome: "failed", diagnostics: "main.c:3: error: expected ';'", truncated: false }],
        ]);
        await expect(page.getByText("main.c:3: error")).toBeVisible();
    },
    "exercise-conflict": async (page) => {
        // Waits for the draft to be read, or the conflict would answer that first read
        await SCREENS.exercise(page);
        const theirs = { type: "code", language_pack: "python", files: [{ path: "main.py", source: "print('theirs')\n" }] };
        await page.route(DRAFT, (route) => route.fulfill({ status: 409, json: { revision: 2, work: theirs } }));
        await page.getByLabel("Code Python").fill("print('mine')\n");
        await expect(page.getByLabel("Version enregistrée")).toBeVisible();
    },
    results: async (page) => {
        await openResults(page, GRADES);
        await expect(page.getByRole("rowheader")).toHaveCount(GRADES.length);
    },
    "results-empty": (page) => openResults(page, []),
};
