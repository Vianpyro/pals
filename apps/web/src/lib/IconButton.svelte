<script lang="ts">
    import Icon from "./Icon.svelte";
    import type { IconName } from "./icons.ts";

    // `toggle` is an option that is on or off, or a part it shows or hides
    let {
        icon,
        label,
        toggle,
        onclick,
    }: {
        icon: IconName;
        label: string;
        toggle?: { kind: "pressed" | "expanded"; on: boolean };
        onclick: () => void;
    } = $props();
</script>

<button
    class="press"
    type="button"
    title={label}
    aria-label={label}
    aria-pressed={toggle?.kind === "pressed" ? toggle.on : undefined}
    aria-expanded={toggle?.kind === "expanded" ? toggle.on : undefined}
    {onclick}
>
    <Icon name={icon} />
</button>

<style>
    button {
        display: inline-flex;
        flex: none;
        align-items: center;
        justify-content: center;
        width: var(--size-control);
        height: var(--size-control);
        padding: 0;
        border: var(--border-width) solid transparent;
        border-radius: var(--radius-sm);
        background: transparent;
        color: var(--text-2);
        cursor: pointer;
        transition:
            background-color var(--dur-fast) ease,
            color var(--dur-fast) ease,
            transform var(--dur-fast) var(--ease-out);
    }

    button[aria-pressed="true"] {
        border-color: var(--accent-text);
        background: var(--accent-subtle);
        color: var(--accent-text);
    }

    button[aria-expanded="true"] :global(.icon) {
        transform: rotate(90deg);
    }

    @media (hover: hover) and (pointer: fine) {
        button:not([aria-pressed="true"]):hover {
            background: var(--surface-3);
            color: var(--text-1);
        }
    }
</style>
