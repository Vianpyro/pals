<script lang="ts">
    import type { CatalogEntry } from "@log791/contracts/CatalogEntry";
    import type { Translate } from "./lib/i18n.ts";
    import { availabilityText } from "./lib/messages.ts";

    let {
        t,
        entries,
        labelledBy,
        onOpen,
        onResults,
    }: {
        t: Translate;
        entries: CatalogEntry[];
        labelledBy: string;
        onOpen: (entry: CatalogEntry) => void;
        // Only for who may read them (ADR-0049); a closed activity has them too
        onResults?: (entry: CatalogEntry) => void;
    } = $props();

    // One instant per list: two activities never disagree about what time it is
    const now = $derived.by(() => {
        void entries;
        return new Date();
    });
</script>

<!-- Titles come from course content: Svelte inserts them as text, never as HTML (ADR-0023) -->
<ul aria-labelledby={labelledBy}>
    {#each entries as entry (entry.id)}
        {@const note = availabilityText(t, entry, now)}
        <li>
            <button type="button" disabled={!entry.open} onclick={() => onOpen(entry)}>{entry.title}</button>
            {#if note}— {note}{/if}
            {#if onResults}
                <button type="button" aria-label={t("catalog.resultsOf", { title: entry.title })} onclick={() => onResults(entry)}>
                    {t("catalog.results")}
                </button>
            {/if}
        </li>
    {/each}
</ul>
