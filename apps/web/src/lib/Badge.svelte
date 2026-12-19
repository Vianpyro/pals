<script lang="ts">
    import Icon from "./Icon.svelte";
    import type { Family } from "./badges.ts";
    import type { IconName } from "./icons.ts";

    // Icon and label always, because colour alone cannot carry the meaning (WCAG 1.4.1)
    let { family, icon, label }: { family: Family; icon: IconName; label: string } = $props();
</script>

<span class="badge {family}"><Icon name={icon} size="small" />{label}</span>

<style>
    .badge {
        display: inline-flex;
        align-items: center;
        gap: var(--space-1);
        padding: var(--space-half) var(--space-1);
        border-radius: var(--radius-xs);
        font-size: var(--text-caption);
        line-height: var(--leading-caption);
        font-weight: var(--weight-medium);
        white-space: nowrap;
    }

    .success {
        background: var(--success-bg);
        color: var(--success-fg);
    }

    .danger {
        background: var(--danger-bg);
        color: var(--danger-fg);
    }

    .warning {
        background: var(--warning-bg);
        color: var(--warning-fg);
    }

    .info {
        background: var(--info-bg);
        color: var(--info-fg);
    }
</style>
