<script lang="ts">
    import { closeSearchPanel, findNext, findPrevious, getSearchQuery, replaceAll, replaceNext, SearchQuery, setSearchQuery } from "@codemirror/search";
    import type { EditorState } from "@codemirror/state";
    import { runScopeHandlers, type EditorView } from "@codemirror/view";
    import { untrack } from "svelte";
    import Button from "./Button.svelte";
    import type { Translate } from "./i18n.ts";
    import IconButton from "./IconButton.svelte";
    import { tally, type Tally } from "./tally.ts";

    let { t, view }: { t: Translate; view: EditorView } = $props();

    // The query lives in CodeMirror's state; this panel only shows it
    let shown = $state.raw(untrack(() => view.state));
    let replacing = $state(false);
    const query = $derived(getSearchQuery(shown));
    const found = $derived(tally(shown, query));

    export function refresh(next: EditorState) {
        shown = next;
    }

    function ask(change: { search?: string; replace?: string; caseSensitive?: boolean; wholeWord?: boolean }) {
        const { search, replace, caseSensitive, wholeWord } = query;
        view.dispatch({ effects: setSearchQuery.of(new SearchQuery({ search, replace, caseSensitive, wholeWord, literal: true, ...change })) });
    }

    function told(found: Tally): string {
        if (found.kind === "idle") return "";
        if (found.kind === "many") return t("search.many");
        const { total, current } = found;
        return current === null ? t("search.total", { total }) : t("search.current", { current, total });
    }

    // Enter never reaches the form around the editor, which would submit the code
    const onEnter = (event: KeyboardEvent, run: () => void) => {
        if (event.key !== "Enter" || event.isComposing) return;
        event.preventDefault();
        run();
    };

    function keys(event: KeyboardEvent) {
        if (runScopeHandlers(view, event, "search-panel")) event.preventDefault();
    }
</script>

<!-- The shortcuts of the fields and buttons inside -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="panel" role="search" aria-label={t("search.title")} onkeydown={keys}>
    <div class="row">
        <IconButton
            icon="chevron-right"
            label={t("search.showReplace")}
            toggle={{ kind: "expanded", on: replacing }}
            onclick={() => (replacing = !replacing)}
        />
        <input
            type="text"
            aria-label={t("search.find")}
            placeholder={t("search.find")}
            autocomplete="off"
            autocapitalize="off"
            spellcheck="false"
            value={query.search}
            oninput={(event) => ask({ search: event.currentTarget.value })}
            onkeydown={(event) => onEnter(event, () => (event.shiftKey ? findPrevious : findNext)(view))}
        />
        <div class="tools">
            <IconButton
                icon="case-sensitive"
                label={t("search.case")}
                toggle={{ kind: "pressed", on: query.caseSensitive }}
                onclick={() => ask({ caseSensitive: !query.caseSensitive })}
            />
            <IconButton
                icon="whole-word"
                label={t("search.word")}
                toggle={{ kind: "pressed", on: query.wholeWord }}
                onclick={() => ask({ wholeWord: !query.wholeWord })}
            />
            <span class="count" role="status">{told(found)}</span>
            <IconButton icon="arrow-up" label={t("search.previous")} onclick={() => findPrevious(view)} />
            <IconButton icon="arrow-down" label={t("search.next")} onclick={() => findNext(view)} />
            <IconButton icon="x" label={t("search.close")} onclick={() => closeSearchPanel(view)} />
        </div>
    </div>
    {#if replacing}
        <div class="row replace">
            <input
                type="text"
                aria-label={t("search.replaceWith")}
                placeholder={t("search.replaceWith")}
                autocomplete="off"
                autocapitalize="off"
                spellcheck="false"
                value={query.replace}
                oninput={(event) => ask({ replace: event.currentTarget.value })}
                onkeydown={(event) => onEnter(event, () => replaceNext(view))}
            />
            <div class="tools">
                <Button variant="secondary" onclick={() => replaceNext(view)}>{t("search.replace")}</Button>
                <Button variant="secondary" onclick={() => replaceAll(view)}>{t("search.replaceAll")}</Button>
            </div>
        </div>
    {/if}
</div>

<style>
    .panel {
        display: flex;
        flex-direction: column;
        gap: var(--space-1);
        padding: var(--space-1);
        font-family: var(--font-ui);
        font-size: var(--text-ui);
        line-height: var(--leading-ui);
    }

    .row,
    .tools {
        display: flex;
        align-items: center;
        gap: var(--space-1);
    }

    .row {
        flex-wrap: wrap;
    }

    /* On a line of their own when the pane is narrow */
    .tools {
        margin-inline-start: auto;
    }

    /* Under the field above, past its button */
    .replace {
        padding-inline-start: calc(var(--size-control) + var(--space-1));
    }

    input {
        flex: 1 1 10rem;
        min-width: 0;
        height: var(--size-control);
        padding: 0 var(--space-2);
        border: var(--border-width) solid var(--border-control);
        border-radius: var(--radius-sm);
        background: var(--surface-1);
        font-family: var(--font-code);
        font-variant-ligatures: none;
    }

    input::placeholder {
        color: var(--text-2);
        font-family: var(--font-ui);
    }

    /* Inside, because the editor's frame would cut it */
    input:focus-visible,
    .panel :global(button:focus-visible) {
        outline-offset: calc(-1 * var(--focus-width));
    }

    /* Wide enough for most counts, so that the arrows stay under the pointer */
    .count {
        min-width: 6rem;
        color: var(--text-2);
        font-variant-numeric: tabular-nums;
        text-align: center;
        white-space: nowrap;
    }
</style>
