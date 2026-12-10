<script lang="ts">
    import { ICONS, type IconName } from "./icons.ts";

    // Decorative: the control or text beside it carries the name
    let { name }: { name: IconName } = $props();
</script>

<svg
    class="icon"
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    stroke-width="2"
    stroke-linecap="round"
    stroke-linejoin="round"
    aria-hidden="true"
    focusable="false"
>
    {#each ICONS[name] as d (d)}<path {d} />{/each}
</svg>

<style>
    .icon {
        flex: none;
        width: var(--size-icon);
        height: var(--size-icon);
    }
</style>
