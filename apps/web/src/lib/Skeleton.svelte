<script lang="ts">
    // A screen on its way, in the shape it will have. Shown only where the wait is long enough to see (spec, Doherty)
    let { label, layout }: { label: string; layout: "rows" | "panes" } = $props();
</script>

<div class="skeleton {layout}" aria-busy="true">
    <p class="visually-hidden">{label}</p>
    <div class="title"></div>
    {#if layout === "rows"}
        <div class="block rows-block"></div>
    {:else}
        <div class="split">
            <div class="block"></div>
            <div class="block"></div>
        </div>
    {/if}
</div>

<style>
    .title {
        width: 12rem;
        height: calc(var(--text-title) * var(--leading-title));
        margin-bottom: var(--space-4);
        border-radius: var(--radius-xs);
        background: var(--surface-3);
    }

    .block {
        height: 45dvh;
        border: var(--border-width) solid var(--border);
        border-radius: var(--radius-md);
        background: var(--surface-2);
    }

    .rows-block {
        height: calc(4 * var(--size-row));
    }

    .split {
        display: grid;
        gap: var(--space-6);
    }

    @media (width >= 60rem) {
        .split {
            grid-template-columns: 42fr 58fr;
        }
    }

    @container workbench (min-height: 0) {
        .panes {
            display: flex;
            flex-direction: column;
            height: 100%;
        }

        .title {
            flex: none;
        }

        .split {
            flex: 1;
        }

        .split .block {
            height: auto;
        }
    }
</style>
