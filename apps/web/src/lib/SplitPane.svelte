<script lang="ts" module>
    import { PRESETS } from "./split.ts";

    // Kept from one exercise to the next
    let kept = PRESETS[1];
</script>

<script lang="ts">
    import type { Snippet } from "svelte";
    import { prefersReducedMotion, Spring } from "svelte/motion";
    import { clampSplit, moveSplit, nextPreset, SPLIT_MAX, SPLIT_MIN, stretch } from "./split.ts";

    // Two panes side by side on a wide screen, one above the other on a narrow one
    // `shown`: in the workbench, one pane can take the other's room
    let {
        label,
        hint,
        shown,
        start,
        end,
    }: { label: string; hint: string; shown: "both" | "start" | "end"; start: Snippet; end: Snippet } = $props();

    const split = new Spring(kept, { stiffness: 0.2, damping: 0.85 });
    let panes: HTMLElement;
    // Null when no pointer holds the divider
    let drag: { from: number; moved: boolean } | null = null;

    function settle(target: number) {
        kept = target;
        void split.set(target, { instant: prefersReducedMotion.current });
    }

    function grab(event: PointerEvent & { currentTarget: HTMLElement }) {
        if (event.button !== 0) return;
        event.currentTarget.setPointerCapture(event.pointerId);
        drag = { from: event.clientX, moved: false };
    }

    function pull(event: PointerEvent) {
        if (!drag) return;
        // A hand that shakes while it clicks is not dragging
        drag.moved ||= Math.abs(event.clientX - drag.from) > 3;
        if (!drag.moved) return;
        const { left, width } = panes.getBoundingClientRect();
        void split.set(stretch(((event.clientX - left) / width) * 100), { instant: true });
    }

    function release() {
        if (!drag) return;
        const { moved } = drag;
        drag = null;
        settle(moved ? clampSplit(split.current) : nextPreset(split.target));
    }

    function press(event: KeyboardEvent) {
        const target = moveSplit(event.key, split.target);
        if (target === null) return;
        event.preventDefault();
        settle(target);
    }
</script>

<div class="panes {shown}" bind:this={panes} style:--split={split.current}>
    <div class="pane first">{@render start()}</div>
    <!-- A focusable separator is a widget (ARIA window splitter), which the compiler's rules do not know -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
    <div
        class="divider"
        role="separator"
        tabindex="0"
        aria-orientation="vertical"
        aria-label={label}
        title={hint}
        aria-valuemin={SPLIT_MIN}
        aria-valuemax={SPLIT_MAX}
        aria-valuenow={Math.round(clampSplit(split.target))}
        onpointerdown={grab}
        onpointermove={pull}
        onpointerup={release}
        onpointercancel={release}
        onkeydown={press}
    ></div>
    <div class="pane last">{@render end()}</div>
</div>

<style>
    .panes {
        display: grid;
        grid-template-columns: minmax(0, 1fr);
        gap: var(--space-4);
    }

    .divider {
        display: none;
    }

    @media (width >= 60rem) {
        .panes {
            grid-template-columns: minmax(0, calc(var(--split) * 1%)) var(--space-6) minmax(0, 1fr);
            gap: 0;
        }

        /* The page scrolls with the work; what it is about stays beside it */
        .first {
            position: sticky;
            top: var(--space-4);
            align-self: start;
        }

        .divider {
            display: flex;
            justify-content: center;
            border-radius: var(--radius-xs);
            cursor: col-resize;
            touch-action: none;
        }

        .divider::before {
            content: "";
            width: var(--border-width);
            background: var(--border);
        }

        .divider:hover::before,
        .divider:focus-visible::before {
            width: var(--focus-width);
            background: var(--border-control);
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
