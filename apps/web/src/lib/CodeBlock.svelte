<script lang="ts">
    import { scrollable } from "./scrollable.ts";

    // Text, never HTML: what it shows comes from a program, a compiler or course content (ADR-0023)
    let { text }: { text: string } = $props();
</script>

<pre {@attach scrollable(text)}>{text}</pre>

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

    /* Inside: a scrolling box around it would cut it */
    pre:focus-visible {
        outline-offset: calc(-1 * var(--focus-width));
    }
</style>
