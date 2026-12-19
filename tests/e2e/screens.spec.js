// Every screen, on both engines and in both themes, at the two ends of tests/lighthouse's sizes (ADR-0055)
import { cases, expect, expectAccessible, expectBaseline, test } from "./fixtures.js";
import { SCREENS } from "./screens.js";

const SIZES = {
    desktop: { viewport: { width: 1280, height: 720 } },
    // Touch too, so no hover, no shortcut and larger fields
    phone: { viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true },
};

for (const [size, use] of Object.entries(SIZES)) {
    test.describe(size, () => {
        // The history tells when each run was sent
        test.use({ ...use, timezoneId: "America/Toronto" });

        for (const [name, open] of Object.entries(SCREENS)) {
            test(`${name} is accessible`, async ({ page }) => {
                await open(page);
                await expectAccessible(page);
            });

            test(`${name} looks as reviewed`, async ({ page }) => {
                await open(page);
                await expectBaseline(page, `${size}-${name}`);
            });
        }
    });
}

// WCAG 1.4.10: 1280 px enlarged to 400 %
test.describe("320 px wide", () => {
    test.use({ viewport: { width: 320, height: 640 } });

    for (const [name, open] of Object.entries(SCREENS)) {
        test(`${name} never scrolls sideways`, async ({ page }) => {
            await open(page);
            expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(320);
        });
    }
});

test("on a phone, the first test that fails is not cut", async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    await SCREENS["exercise-failed"](page);
    const cut = () =>
        cases(page).and(page.getByRole("tab", { selected: true })).evaluate((tab) => {
            const [seen, box] = [tab.parentElement.getBoundingClientRect(), tab.getBoundingClientRect()];
            return Math.max(0, seen.left - box.left, box.right - seen.right);
        });
    await expect.poll(cut).toBe(0);
});
