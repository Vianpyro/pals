<script lang="ts">
    import { prefersReducedMotion, type Spring } from "svelte/motion";
    import { clampSplit, moveSplit, nextPreset, stretch, type Range } from "./split.ts";

    // Between two panes side by side: the first one's share of their width
    let {
        label,
        hint,
        range,
        split,
        bounds,
        onsettle,
    }: {
        label: string;
        hint: string;
        range: Range;
        split: Spring<number>;
        /** The two panes and what is between them */
        bounds: () => DOMRect;
        onsettle: (split: number) => void;
    } = $props();

    // Null when no pointer holds the divider
    let drag: { from: number; moved: boolean } | null = null;

    function settle(target: number) {
        onsettle(target);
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
        const { left, width } = bounds();
        void split.set(stretch(range, ((event.clientX - left) / width) * 100), { instant: true });
    }

    function release() {
        if (!drag) return;
        const { moved } = drag;
        drag = null;
        settle(moved ? clampSplit(range, split.current) : nextPreset(range, split.target));
    }

    function press(event: KeyboardEvent) {
        const target = moveSplit(range, event.key, split.target);
        if (target === null) return;
        event.preventDefault();
        settle(target);
    }
</script>

<!-- A focusable separator is a widget (ARIA window splitter), which the compiler's rules do not know -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
    class="divider"
    role="separator"
    tabindex="0"
    aria-orientation="vertical"
    aria-label={label}
    title={hint}
    aria-valuemin={range.min}
    aria-valuemax={range.max}
    aria-valuenow={Math.round(clampSplit(range, split.target))}
    onpointerdown={grab}
    onpointermove={pull}
    onpointerup={release}
    onpointercancel={release}
    onkeydown={press}
></div>

<style>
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
</style>
