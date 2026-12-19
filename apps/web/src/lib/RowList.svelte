<script lang="ts" generics="T">
    import type { Snippet } from "svelte";
    import { stagger } from "./motion.ts";

    // A dense list, one row per item, like an issue list (DESIGN.md, Catalog). A row's main action is
    // its `.main` button, which spans the row's free width (Fitts).
    let {
        items,
        key,
        labelledBy,
        name,
        row,
    }: { items: T[]; key: (item: T) => string; labelledBy: string; name: string; row: Snippet<[T]> } = $props();
</script>

<ul class="rows" aria-labelledby={labelledBy} {@attach stagger(name)}>
    {#each items as item (key(item))}
        <li class="row">{@render row(item)}</li>
    {/each}
</ul>

<style>
    .rows {
        margin: 0;
        padding: 0;
        list-style: none;
        border: var(--border-width) solid var(--border);
        border-radius: var(--radius-md);
        background: var(--surface-1);
    }

    .row {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: var(--space-1) var(--space-3);
        min-height: var(--size-row);
        padding: 0 var(--space-2) 0 0;
    }

    .row + .row {
        border-top: var(--border-width) solid var(--border);
    }

    /* Concentric with the list, its radius minus the border, with no padding between */
    .row:first-child {
        border-start-start-radius: calc(var(--radius-md) - var(--border-width));
        border-start-end-radius: calc(var(--radius-md) - var(--border-width));
    }

    .row:last-child {
        border-end-start-radius: calc(var(--radius-md) - var(--border-width));
        border-end-end-radius: calc(var(--radius-md) - var(--border-width));
    }

    @media (hover: hover) and (pointer: fine) {
        .row:has(:global(.main:enabled)):hover {
            background: var(--surface-2);
        }
    }

    .row:has(:global(.main:enabled:active)) {
        background: var(--surface-3);
    }

    .row :global(.main) {
        flex: 1 1 12rem;
        align-self: stretch;
        min-height: var(--size-row);
        padding: var(--space-1) var(--space-3);
        border: 0;
        border-radius: inherit;
        background: none;
        font-weight: var(--weight-medium);
        text-align: start;
        cursor: pointer;
    }

    .row :global(.main:disabled) {
        color: var(--text-2);
        font-weight: var(--weight-regular);
        cursor: default;
    }
</style>
