// Motion primitives (ADR-0055). Durations and curves come from tokens.css; prefers-reduced-motion is
// the only switch, and turns off stagger and view transitions. motion.css holds the CSS half.
import { tick } from "svelte";
import type { Attachment } from "svelte/attachments";
import { prefersReducedMotion } from "svelte/motion";

const STAGGERED = 12;
const STAGGER_SPAN_MS = 300;

/** Start delays for a first render's items: one step apart, all ended within the span; none past 12 items */
export function staggerDelays(count: number, step: number, duration: number): number[] {
    if (count > STAGGERED) return [];
    const spaced = count > 1 ? Math.min(step, Math.max(0, STAGGER_SPAN_MS - duration) / (count - 1)) : 0;
    return Array.from({ length: count }, (_, index) => index * spaced);
}

const token = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();

const staggered = new Set<string>();

/**
 * The items of the list called `name` enter one after another, the first time it renders in this page
 * load only: coming back to it, or items added later, appear at once.
 */
export const stagger =
    (name: string): Attachment<HTMLElement> =>
    (list) => {
        if (staggered.has(name)) return;
        staggered.add(name);
        if (prefersReducedMotion.current) return;
        const duration = parseFloat(token("--dur-fast"));
        const easing = token("--ease-out");
        const items = [...list.children];
        staggerDelays(items.length, parseFloat(token("--stagger-step")), duration).forEach((delay, index) =>
            items[index].animate([{ opacity: 0, transform: "translateY(8px)" }], { duration, delay, easing, fill: "backwards" }),
        );
    };

type Shown = string | number | boolean | null;

const shown = new WeakMap<Element, Shown>();

/**
 * Tints the element for 1 s when `value` changes in place, never on its first render. Put the
 * element inside an aria-live="polite" region so the change is also heard.
 */
export const changed =
    (value: Shown): Attachment<HTMLElement> =>
    (element) => {
        if (!shown.has(element)) {
            shown.set(element, value);
            // From the first render, so the tint's positioning never changes the element mid-life
            element.dataset.tint = "";
            return;
        }
        const before = shown.get(element);
        shown.set(element, value);
        if (Object.is(before, value)) return;
        // Two names, so a change during the tint restarts it
        element.dataset.tint = element.dataset.tint === "a" ? "b" : "a";
    };

let running: ViewTransition | undefined;

/**
 * Applies a route change inside a view transition, or at once without one (older SEB WebKit, or
 * reduced motion). A new navigation skips the transition still running rather than queueing.
 */
export function navigate(update: () => void) {
    running?.skipTransition();
    running = undefined;
    if (prefersReducedMotion.current || !("startViewTransition" in document)) {
        update();
        return;
    }
    running = document.startViewTransition(async () => {
        update();
        await tick();
    });
    // A skipped transition rejects `ready`; that is the intent, not an error
    running.ready.catch(() => {});
}
