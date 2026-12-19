<script lang="ts">
    import type { Snippet } from "svelte";
    import Icon from "./Icon.svelte";
    import type { IconName } from "./icons.ts";

    // One primary per view (DESIGN.md, Von Restorff); everything else is secondary or ghost
    // Named props instead of a spread, because spreading attributes pulls in a large part of Svelte's runtime
    type Common = {
        variant: "primary" | "secondary" | "ghost";
        icon?: IconName;
        // Must contain the visible text (WCAG 2.5.3)
        "aria-label"?: string;
        children: Snippet;
    };
    // With `href` it leaves the page like a link, so it is one (an OpenID sign-in)
    type Action = { href?: never; type?: "button" | "submit"; disabled?: boolean; onclick?: (event: MouseEvent) => void };
    type Link = { href: string; type?: never; disabled?: never; onclick?: never };

    let { variant, icon, href, type = "button", disabled = false, onclick, "aria-label": label, children }: Common & (Action | Link) = $props();
</script>

{#snippet content()}
    {#if icon}<Icon name={icon} />{/if}
    <span class="label">{@render children()}</span>
{/snippet}

{#if href}
    <a class="button press {variant}" {href} aria-label={label}>{@render content()}</a>
{:else}
    <button class="button press {variant}" {type} {disabled} {onclick} aria-label={label}>{@render content()}</button>
{/if}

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
        text-decoration: none;
        white-space: nowrap;
        cursor: pointer;
        transition:
            background-color var(--dur-fast) ease,
            color var(--dur-fast) ease,
            transform var(--dur-fast) var(--ease-out);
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
</style>
