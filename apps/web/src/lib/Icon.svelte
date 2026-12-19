<script lang="ts">
    import { ICONS, type IconName } from "./icons.ts";

    // Decorative, since the control or text beside it carries the name
    let { name, size = "regular" }: { name: IconName; size?: "regular" | "small" } = $props();
</script>

<svg
    class="icon {size}"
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

    .small {
        width: var(--size-icon-small);
        height: var(--size-icon-small);
    }
</style>
