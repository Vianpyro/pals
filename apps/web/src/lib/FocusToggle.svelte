<script lang="ts">
    import IconButton from "./IconButton.svelte";
    import type { Translate } from "./i18n.ts";
    import { focusOn, hasFocus, leaveFocus, type Layout, type Pane } from "./layout.ts";

    // Gives a pane the whole workbench, then gives it back; where the page scrolls, there is nothing to give
    let { t, pane, layout = $bindable() }: { t: Translate; pane: Pane; layout: Layout } = $props();

    const focused = $derived(hasFocus(layout, pane));
</script>

<span class="toggle">
    <IconButton
        icon={focused ? "minimize" : "maximize"}
        label={t(focused ? "focus.leave" : `focus.${pane}`)}
        onclick={() => (layout = focused ? leaveFocus(layout) : focusOn(layout, pane))}
    />
</span>

<style>
    .toggle {
        display: none;
    }

    @container workbench (min-height: 0) {
        .toggle {
            display: contents;
        }
    }
</style>
