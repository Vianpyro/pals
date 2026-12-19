<script lang="ts">
    import { highlight } from "./highlight.ts";
    import { scrollable } from "./scrollable.ts";
    import "./syntax.css";

    // Text, never HTML, because what it shows comes from a program, a compiler or course content (ADR-0023)
    let { text, language = null }: { text: string; language?: string | null } = $props();
</script>

<pre {@attach scrollable(text)}>{#await highlight(text, language)}{text}{:then tokens}{#each tokens as token}{#if token.classes}<span class={token.classes}>{token.text}</span>{:else}{token.text}{/if}{/each}{/await}</pre>

<style>
    pre {
        max-height: var(--code-height, 14lh);
        margin: 0;
        padding: var(--space-2);
        overflow: auto;
        border: var(--border-width) solid var(--border);
        border-radius: var(--radius-sm);
        background: var(--surface-1);
        font-size: var(--text-ui);
        line-height: var(--leading-code);
        overflow-wrap: normal;
        tab-size: 4;
    }

    /* Inside, because a scrolling box around it would cut it */
    pre:focus-visible {
        outline-offset: calc(-1 * var(--focus-width));
    }
</style>
