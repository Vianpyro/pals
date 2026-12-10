<script lang="ts">
    import { scrollable } from "./scrollable.ts";

    // Text, never HTML: what it shows comes from a program, a compiler or course content (ADR-0023)
    let { text }: { text: string } = $props();
</script>

<pre {@attach scrollable(text)}>{text}</pre>

<style>
    pre {
        max-height: 14lh;
        margin: 0;
        padding: var(--space-2);
        overflow: auto;
        border: var(--border-width) solid var(--border);
        border-radius: var(--radius-sm);
        background: var(--surface-1);
        line-height: var(--leading-code);
    }
</style>
