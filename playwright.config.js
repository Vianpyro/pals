import { defineConfig, devices } from "@playwright/test";

// The student's journeys against the dev stack (spec D12), with nginx and its real CSP, the API and the judge.
// Needs the demo running (demo.sh) and is run from the dev container, where nginx is localhost.
// HTTPS with the dev container's self-signed certificate, because WebKit keeps the Secure session cookie only over HTTPS.
export default defineConfig({
    testDir: "tests/e2e",
    forbidOnly: Boolean(process.env.CI),
    reporter: "list",
    // Taken in the dev container, where CI compares them too, because text is drawn differently elsewhere
    snapshotPathTemplate: "{testDir}/baselines/{projectName}/{arg}{ext}",
    // The default, 0.2, lets a paler text or another radius through
    expect: { toHaveScreenshot: { threshold: 0.05 } },
    use: {
        baseURL: process.env.BASE_URL ?? "https://localhost",
        ignoreHTTPSErrors: true,
        locale: "fr-CA",
        trace: "retain-on-failure",
    },
    // The two engines of Safe Exam Browser, Chromium on Windows and WebKit on macOS.
    // One account each, because a run replaces the same student's run still waiting (ADR-0030).
    projects: [
        { name: "chromium", use: { ...devices["Desktop Chrome"], student: "etudiant1" } },
        { name: "webkit", use: { ...devices["Desktop Safari"], student: "etudiant2" } },
    ],
});
