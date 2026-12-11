import type { SearchQuery } from "@codemirror/search";
import type { EditorState } from "@codemirror/state";

/** Past this, the exact number helps nobody, and counting a whole file on every key would slow typing */
export const MOST = 999;

export type Tally = { kind: "idle" } | { kind: "found"; total: number; current: number | null } | { kind: "many" };

/** How many matches the text holds, and which one is selected, from 1 */
export function tally(state: EditorState, query: SearchQuery): Tally {
    if (!query.valid) return { kind: "idle" };
    const { from, to } = state.selection.main;
    const matches = query.getCursor(state);
    let total = 0;
    let current: number | null = null;
    for (let match = matches.next(); !match.done; match = matches.next()) {
        if (++total > MOST) return { kind: "many" };
        if (match.value.from === from && match.value.to === to) current = total;
    }
    return { kind: "found", total, current };
}
