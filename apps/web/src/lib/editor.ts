// The code editor (ADR-0034): CodeMirror, dressed in the tokens. CodeField.svelte is its only user.
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { bracketMatching, indentOnInput, indentUnit, syntaxHighlighting } from "@codemirror/language";
import { Annotation, Compartment, EditorState } from "@codemirror/state";
import { EditorView, keymap, lineNumbers } from "@codemirror/view";
import { closeSearchPanel } from "@codemirror/search";
import { classHighlighter } from "@lezer/highlight";
import { StyleModule } from "style-mod";
import { loadLanguage } from "./highlight.ts";
import type { Translate } from "./i18n.ts";
import { searchWith } from "./search.ts";

// CodeMirror writes its styles in a <style>, which the CSP refuses; adopted sheets are allowed. It adopts them by
// itself only in a shadow root, where Chrome on Android loses the cursor and types backwards.
const sheets = new Map<StyleModule, CSSStyleSheet>();
function sheetOf(module: StyleModule): CSSStyleSheet {
    let sheet = sheets.get(module);
    if (!sheet) {
        sheet = new CSSStyleSheet();
        sheet.replaceSync(module.getRules());
        sheets.set(module, sheet);
    }
    return sheet;
}
StyleModule.mount = (root, modules) => {
    const own = [modules].flat().map(sheetOf);
    root.adoptedStyleSheets = [...own, ...root.adoptedStyleSheets.filter((sheet) => !own.includes(sheet))];
};

export type EditorOptions = {
    t: Translate;
    source: string;
    /** As loadLanguage reads it */
    language: string;
    /** Ids of the elements that name and describe it */
    labelledBy: string;
    describedBy: string;
    /** What was typed, pasted or undone; never what show() put there */
    onEdit: (source: string) => void;
    onSubmit: () => void;
};

export type Editor = {
    /** Replaces the text unless it is already this one. Undo brings the former one back. */
    show: (source: string) => void;
    destroy: () => void;
};

const theme = EditorView.theme({
    "&": { height: "100%" },
    "&.cm-focused": { outline: "none" },
    ".cm-scroller": { fontFamily: "inherit", lineHeight: "inherit" },
    ".cm-content": { padding: "var(--space-2) 0", caretColor: "inherit" },
    ".cm-line": { padding: "0 var(--space-3) 0 var(--space-2)" },
    ".cm-gutters": { border: "none", backgroundColor: "var(--surface-1)", color: "var(--text-2)" },
    ".cm-lineNumbers .cm-gutterElement": { minWidth: "4ch", padding: "0 var(--space-1) 0 var(--space-2)", fontVariantNumeric: "tabular-nums" },
    "&.cm-focused .cm-matchingBracket": { backgroundColor: "var(--surface-3)", outline: "var(--border-width) solid var(--border-control)" },
    "&.cm-focused .cm-nonmatchingBracket": { backgroundColor: "var(--danger-bg)" },
});

/** Put there by the page, not by the student */
const shown = Annotation.define<true>();

// Tab indents, so the keyboard must have a way out (WCAG 2.1.2). CodeMirror's own lasts two seconds after
// Escape: too short for some. This one lasts until another key, or until the editor is left.
const leaveWithTab = [
    keymap.of([
        {
            key: "Escape",
            run: (view) => {
                closeSearchPanel(view);
                view.setTabFocusMode(Number.POSITIVE_INFINITY);
                return true;
            },
        },
    ]),
    EditorView.domEventHandlers({ blur: (_, view) => view.setTabFocusMode(false) }),
];

export function openEditor(parent: HTMLElement, { t, source, language, labelledBy, describedBy, onEdit, onSubmit }: EditorOptions): Editor {
    const submit = () => {
        onSubmit();
        return true;
    };
    const grammar = new Compartment();
    const view = new EditorView({
        parent,
        doc: source,
        extensions: [
            // Either, on any system, before the default keymap, which opens a line with one of them
            keymap.of([
                { key: "Ctrl-Enter", run: submit },
                { key: "Meta-Enter", run: submit },
            ]),
            leaveWithTab,
            searchWith(t),
            keymap.of([indentWithTab, ...defaultKeymap, ...historyKeymap]),
            history(),
            lineNumbers(),
            indentUnit.of("    "),
            indentOnInput(),
            bracketMatching(),
            syntaxHighlighting(classHighlighter),
            grammar.of([]),
            theme,
            EditorState.phrases.of({ "Selection deleted": t("editor.deleted") }),
            // A tabindex says to checkers and older browsers what contenteditable implies: the keyboard scrolls it
            EditorView.contentAttributes.of({ tabindex: "0", "aria-labelledby": labelledBy, "aria-describedby": describedBy, "aria-required": "true" }),
            EditorView.updateListener.of(({ docChanged, transactions, state }) => {
                if (docChanged && !transactions.some((transaction) => transaction.annotation(shown))) onEdit(state.doc.toString());
            }),
        ],
    });
    void loadLanguage(language).then((support) => support && view.dispatch({ effects: grammar.reconfigure(support) }));

    return {
        show(source) {
            const { doc } = view.state;
            const text = view.state.toText(source);
            if (!text.eq(doc)) view.dispatch({ changes: { from: 0, to: doc.length, insert: text }, annotations: shown.of(true) });
        },
        destroy: () => view.destroy(),
    };
}
