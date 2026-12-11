<script lang="ts">
    import { untrack, type Snippet } from "svelte";
    import { openEditor, type Editor } from "./editor.ts";
    import type { Translate } from "./i18n.ts";

    let {
        t,
        label,
        language,
        source = $bindable(),
        describedBy,
        onedit,
        onsubmit,
        tools,
    }: {
        t: Translate;
        label: string;
        language: string;
        /** Null until it is read: an empty frame stands for the editor, and nothing can be typed */
        source: string | null;
        /** Id of what is told of the code, after how to leave the editor */
        describedBy: string;
        onedit: (source: string) => void;
        onsubmit: () => void;
        /** At the end of the heading */
        tools: Snippet;
    } = $props();

    const id = $props.id();
    let editor = $state.raw<Editor>();

    // Opened once: what changes afterwards goes through show()
    const open = (frame: HTMLElement) =>
        untrack(() => {
            const opened = openEditor(frame, {
                t,
                source: source ?? "",
                language,
                labelledBy: `${id}-label`,
                describedBy: `${id}-leave ${describedBy}`,
                onEdit: (typed) => {
                    source = typed;
                    onedit(typed);
                },
                onSubmit: () => onsubmit(),
            });
            editor = opened;
            return () => opened.destroy();
        });

    $effect(() => {
        if (source !== null) editor?.show(source);
    });
</script>

<div class="field">
    <div class="heading">
        <span id="{id}-label" class="label">{label}</span>
        <span id="{id}-leave" class="hint">{t("editor.leave")}</span>
        {@render tools()}
    </div>
    {#if source === null}
        <div class="frame" aria-busy="true"></div>
    {:else}
        <div class="frame" {@attach open}></div>
    {/if}
</div>

<style>
    .field {
        display: flex;
        flex-direction: column;
        gap: var(--space-1);
    }

    .heading {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        column-gap: var(--space-3);
    }

    .label {
        margin-inline-end: auto;
        font-weight: var(--weight-medium);
    }

    .hint {
        color: var(--text-2);
        font-size: var(--text-caption);
    }

    /* A touch screen has no such keys */
    @media (pointer: coarse) {
        .hint {
            display: none;
        }
    }

    .frame {
        height: clamp(14lh, 45dvh, 36lh);
        overflow: hidden;
        border: var(--border-width) solid var(--border-control);
        border-radius: var(--radius-md);
        background: var(--surface-1);
        font-family: var(--font-code);
        font-size: var(--text-field);
        font-variant-ligatures: none;
        line-height: var(--leading-code);
        resize: vertical;
    }

    @container workbench (min-height: 0) {
        .field {
            flex: 1;
            min-height: 0;
        }

        .frame {
            flex: 1;
            height: auto;
            min-height: 0;
            resize: none;
        }
    }

    .frame[aria-busy] {
        background: var(--surface-2);
        resize: none;
    }

    /* The code's focus: the search panel's fields show their own */
    .frame:has(:global(.cm-content:focus)) {
        outline: var(--focus-width) solid var(--focus-ring);
        outline-offset: var(--focus-offset);
    }
</style>
