<script lang="ts">
    import type { SpaceEntry } from "@pals/contracts/SpaceEntry";
    import RowList from "./lib/RowList.svelte";
    import type { Translate } from "./lib/i18n.ts";

    let { t, spaces, onOpen }: { t: Translate; spaces: SpaceEntry[]; onOpen: (space: SpaceEntry) => void } = $props();
</script>

<section aria-labelledby="home-title">
    <h1 id="home-title">{t("home.title")}</h1>
    {#if spaces.length === 0}
        <p class="empty">{t("home.empty")}</p>
    {:else}
        <RowList items={spaces} key={(space) => space.id} labelledBy="home-title" name="home">
            {#snippet row(space)}
                <button type="button" class="main" onclick={() => onOpen(space)}>{space.title}</button>
                <span class="meta">{space.course} · {space.term}</span>
            {/snippet}
        </RowList>
    {/if}
</section>

<style>
    .empty {
        margin: 0;
        color: var(--text-2);
    }

    .meta {
        color: var(--text-2);
        font-variant-numeric: tabular-nums;
        text-transform: uppercase;
        white-space: nowrap;
    }
</style>
