// The theme the page shows and the one the account keeps (ADR-0055). public/theme.js applies the
// cookie before the first paint; this follows the choices made afterwards.
import type { ThemePreference } from "@log791/contracts/ThemePreference";
import type { Failure, Outcome } from "@log791/ui/api";

const CYCLE: readonly ThemePreference[] = ["system", "light", "dark"];

export const nextTheme = (theme: ThemePreference) => CYCLE[(CYCLE.indexOf(theme) + 1) % CYCLE.length];

/** What theme.js applied, or the device's theme when it applied none */
export const shownTheme = (dataset: DOMStringMap): ThemePreference =>
    dataset.theme === "light" || dataset.theme === "dark" ? dataset.theme : "system";

export function showTheme(theme: ThemePreference, dataset: DOMStringMap) {
    if (theme === "system") delete dataset.theme;
    else dataset.theme = theme;
}

/**
 * Saves each choice after the one before, so the account ends on the last one made even when its
 * requests would cross. A refusal that no later choice follows hands back the last theme saved.
 */
export function themeSaver(
    save: (theme: ThemePreference) => Promise<Outcome<unknown>>,
    onRefused: (saved: ThemePreference, failure: Failure) => void,
) {
    let saved: ThemePreference = "system";
    let queue = Promise.resolve();
    let made = 0;
    return {
        /** The account's theme as the server last told it */
        known(theme: ThemePreference) {
            saved = theme;
        },
        choose(theme: ThemePreference) {
            const choice = ++made;
            queue = queue.then(async () => {
                const outcome = await save(theme);
                if (outcome.ok) saved = theme;
                else if (choice === made) onRefused(saved, outcome.failure);
            });
            return queue;
        },
        /** Settles once every choice made so far is saved or refused */
        flush: () => queue,
    };
}
