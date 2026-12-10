<script lang="ts">
    import Icon from "./Icon.svelte";

    // Shown where the failure happened, and read out as it appears. `id` lets a field point at it.
    let { text, id }: { text: string; id?: string } = $props();
</script>

<p class="alert" {id} role="alert"><Icon name="circle-alert" />{text}</p>

<style>
    .alert {
        display: flex;
        gap: var(--space-2);
        margin: 0;
        color: var(--danger-fg);
    }

    .alert :global(.icon) {
        margin-top: calc((1lh - var(--size-icon)) / 2);
    }
</style>
