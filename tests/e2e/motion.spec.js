// prefers-reduced-motion is the only motion switch (ADR-0055). Under it nothing moves, and a fade lasts 120 ms at most
import { expect, test } from "./fixtures.js";
import { giveResults, openResults, passSum, SCREENS } from "./screens.js";

const FADE_MS = 120;

// Every animation the page runs, seen frame by frame, with what it changes and how long each change takes
function recordMotion() {
    const TIMING = ["offset", "computedOffset", "easing", "composite"];
    const seen = new WeakSet();
    window.motion = [];

    function read({ effect }) {
        const frames = effect.getKeyframes();
        const { duration } = effect.getComputedTiming();
        const element = `${effect.target.localName}.${effect.target.className}${effect.pseudoElement ?? ""}`;
        for (const property of new Set(frames.flatMap(Object.keys))) {
            if (TIMING.includes(property)) continue;
            const stops = frames.filter((frame) => property in frame);
            // A value held between two keyframes is not a change
            const changes = stops.slice(1).flatMap((stop, index) =>
                stop[property] === stops[index][property] ? [] : [(stop.computedOffset - stops[index].computedOffset) * duration],
            );
            // One keyframe alone starts from or ends on the element's own style
            const ms = stops.length === 1 ? duration : Math.max(0, ...changes);
            if (ms > 0) window.motion.push({ element, property, ms: Math.round(ms) });
        }
    }

    (function look() {
        for (const animation of document.getAnimations()) {
            if (seen.has(animation)) continue;
            seen.add(animation);
            read(animation);
        }
        requestAnimationFrame(look);
    })();
}

const FADES = ["opacity", "color", "backgroundColor"];

async function expectReduced(page) {
    await expect.poll(() => page.evaluate(() => document.getAnimations().length)).toBe(0);
    const motion = await page.evaluate(() => window.motion);
    expect(motion.filter(({ property, ms }) => !FADES.includes(property) || ms > FADE_MS)).toEqual([]);
    return motion;
}

test.beforeEach(({ page }) => page.addInitScript(recordMotion));

// On the production build, which rewrites the durations the script reads
test("a short list's items enter one after another", async ({ page }) => {
    await SCREENS.catalog(page);
    await expect
        .poll(() => page.evaluate(() => window.motion.filter(({ property }) => property === "transform")))
        .toEqual(Array(5).fill({ element: expect.stringMatching(/^li/), property: "transform", ms: FADE_MS }));
});

test.describe("with reduced motion", () => {
    test.use({ contextOptions: { reducedMotion: "reduce" } });

    test("a submission goes from the catalog to its verdict without moving", async ({ page }) => {
        await passSum(page);
        const motion = await expectReduced(page);
        // The verdict still fades in, which shows the recorder sees motion at all
        expect(motion).toContainEqual({ element: expect.stringContaining("peak"), property: "opacity", ms: FADE_MS });
    });

    test("a grade that changes is marked without moving", async ({ page }) => {
        const grade = { kind: "member", provider: "ets", subject: "etudiant1", name: null, email: null, group: "g01", status: "graded", grade: 50 };
        await openResults(page, [grade]);
        await giveResults(page, [{ ...grade, grade: 75 }]);
        await expect(page.getByRole("row", { name: "etudiant1" })).toContainText("75 / 100", { timeout: 10_000 });
        const motion = await expectReduced(page);
        expect(motion).toContainEqual({ element: expect.stringContaining("::before"), property: "opacity", ms: FADE_MS });
    });
});
