// Search and replace in the editor, because the browser's own finds only the lines CodeMirror has drawn
import { closeSearchPanel, findNext, findPrevious, openSearchPanel, search } from "@codemirror/search";
import { EditorState, type Extension } from "@codemirror/state";
import { EditorView, keymap } from "@codemirror/view";
import { mount, unmount } from "svelte";
import type { Translate } from "./i18n.ts";
import SearchPanel from "./SearchPanel.svelte";

const theme = EditorView.theme({
    ".cm-panels": { backgroundColor: "var(--surface-2)", color: "var(--text-1)" },
    ".cm-panels-top": { borderBottom: "var(--border-width) solid var(--border)" },
    ".cm-searchMatch": { backgroundColor: "var(--accent-subtle)" },
    // Set apart from other matches by more than colour, and without the selection, which goes when the panel has focus
    ".cm-searchMatch-selected": { outline: "var(--focus-width) solid var(--accent-text)" },
});

export const searchWith = (t: Translate): Extension => [
    search({
        top: true,
        // A backslash is literal, because code is full of "\n"
        literal: true,
        createPanel: (view) => {
            const dom = document.createElement("div");
            const panel = mount(SearchPanel, { target: dom, props: { t, view } });
            const field = dom.querySelector("input");
            // How CodeMirror finds it again when the shortcut is pressed twice
            field?.setAttribute("main-field", "true");
            const start = () => {
                field?.focus();
                field?.select();
            };
            return { dom, top: true, mount: start, update: ({ state }) => panel.refresh(state), destroy: () => void unmount(panel) };
        },
    }),
    keymap.of([
        { key: "Mod-f", run: openSearchPanel, scope: "editor search-panel" },
        { key: "F3", run: findNext, shift: findPrevious, scope: "editor search-panel", preventDefault: true },
        { key: "Mod-g", run: findNext, shift: findPrevious, scope: "editor search-panel", preventDefault: true },
        // From the code, Escape belongs to editor.ts
        { key: "Escape", run: closeSearchPanel, scope: "search-panel" },
    ]),
    EditorState.phrases.of({
        "current match": t("search.match"),
        "on line": t("search.onLine"),
        "replaced match on line $": t("search.replacedOne"),
        "replaced $ matches": t("search.replacedAll"),
    }),
    theme,
];
