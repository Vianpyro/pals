<script lang="ts">
    import type { Snippet } from "svelte";
    import Icon from "./Icon.svelte";
    import type { IconName } from "./icons.ts";

    // One primary per view (DESIGN.md, Von Restorff); everything else is secondary or ghost
    // Named props, not a spread: spreading attributes pulls in a large part of Svelte's runtime
    let {
        variant,
        icon,
        type = "button",
        disabled = false,
        onclick,
        "aria-label": label,
        children,
    }: {
        variant: "primary" | "secondary" | "ghost";
        icon?: IconName;
        type?: "button" | "submit";
        disabled?: boolean;
        onclick?: (event: MouseEvent) => void;
        // Must contain the visible text (WCAG 2.5.3)
        "aria-label"?: string;
        children: Snippet;
    } = $props();
</script>

<button class="button {variant}" {type} {disabled} {onclick} aria-label={label}>
    {#if icon}<Icon name={icon} />{/if}
    <span class="label">{@render children()}</span>
</button>

<style>
    .button {
        display: inline-flex;
        align-items: center;
        gap: var(--space-2);
        height: var(--size-control);
        padding: 0 var(--space-3);
        border: var(--border-width) solid transparent;
        border-radius: var(--radius-sm);
        font-weight: var(--weight-medium);
        white-space: nowrap;
        cursor: pointer;
        transition:
            background-color var(--dur-fast) ease,
            color var(--dur-fast) ease,
            transform var(--dur-fast) var(--ease-out);
    }

    /* Anticipation: the press answers at once, before the action does (Doherty) */
    .button:active:not(:disabled) {
        transform: scale(0.97);
    }

    .button:disabled {
        background: var(--surface-2);
        border-color: var(--border);
        color: var(--text-disabled);
        cursor: not-allowed;
    }

    .primary {
        background: var(--accent);
        color: var(--accent-fg);
    }

    .secondary {
        background: var(--surface-2);
        border-color: var(--border);
        color: var(--text-1);
    }

    .ghost {
        background: transparent;
        color: var(--text-2);
    }

    @media (hover: hover) and (pointer: fine) {
        .primary:hover:not(:disabled) {
            background: var(--accent-hover);
        }

        .secondary:hover:not(:disabled),
        .ghost:hover:not(:disabled) {
            background: var(--surface-3);
            color: var(--text-1);
        }
    }

    @media (prefers-reduced-motion: reduce) {
        .button:active:not(:disabled) {
            transform: none;
        }
    }
</style>
