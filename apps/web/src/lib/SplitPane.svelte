<script lang="ts" module>
    import { STATEMENT } from "./split.ts";

    // Kept from one exercise to the next
    let kept = STATEMENT.start;
</script>

<script lang="ts">
    import type { Snippet } from "svelte";
    import { Spring } from "svelte/motion";
    import Divider from "./Divider.svelte";

    // Two panes side by side on a wide screen, one above the other on a narrow one
    // With `shown`, one pane can take the other's room in the workbench
    let {
        label,
        hint,
        shown,
        start,
        end,
    }: { label: string; hint: string; shown: "both" | "start" | "end"; start: Snippet; end: Snippet } = $props();

    const split = new Spring(kept, { stiffness: 0.2, damping: 0.85 });
    let panes: HTMLElement;
</script>

<div class="panes {shown}" bind:this={panes} style:--split={split.current}>
    <div class="pane first">{@render start()}</div>
    <div class="between">
        <Divider {label} {hint} range={STATEMENT} {split} bounds={() => panes.getBoundingClientRect()} onsettle={(target) => (kept = target)} />
    </div>
    <div class="pane last">{@render end()}</div>
</div>

<style>
    .panes {
        display: grid;
        grid-template-columns: minmax(0, 1fr);
        gap: var(--space-4);
    }

    .between {
        display: none;
    }

    @media (width >= 60rem) {
        .panes {
            grid-template-columns: minmax(0, calc(var(--split) * 1%)) var(--space-6) minmax(0, 1fr);
            gap: 0;
        }

        /* The page scrolls with the work, and the first pane, what the work is about, stays beside it */
        .first {
            position: sticky;
            top: var(--space-4);
            align-self: start;
        }

        .between {
            display: contents;
        }
    }

    /* Each pane has the height of the workbench, and scrolls by itself (App.svelte) */
    @container workbench (min-height: 0) {
        .panes {
            height: 100%;
            grid-template-rows: minmax(0, 1fr);
        }

        .first {
            position: static;
            align-self: stretch;
        }

        .start,
        .end {
            grid-template-columns: minmax(0, 1fr);
        }

        .start > :not(.first),
        .end > :not(.last) {
            display: none;
        }
    }
</style>
