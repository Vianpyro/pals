<script lang="ts">
    import type { CatalogEntry } from "@pals/contracts/CatalogEntry";
    import Badge from "./lib/Badge.svelte";
    import Button from "./lib/Button.svelte";
    import RowList from "./lib/RowList.svelte";
    import type { Translate } from "./lib/i18n.ts";
    import { availability, type Availability } from "./lib/messages.ts";

    let {
        t,
        entries,
        onOpen,
        onResults,
    }: {
        t: Translate;
        entries: CatalogEntry[];
        onOpen: (entry: CatalogEntry) => void;
        // Only for those who may read them (ADR-0049); a closed activity has them too
        onResults?: (entry: CatalogEntry) => void;
    } = $props();

    // One instant per list, so two activities never disagree about the time
    const now = $derived.by(() => {
        void entries;
        return new Date();
    });

    const BADGES = {
        open: { family: "success", icon: "lock-open", label: "catalog.open" },
        readOnly: { family: "info", icon: "eye", label: "catalog.readOnly" },
        upcoming: { family: "info", icon: "clock", label: "catalog.upcoming" },
        closed: { family: "info", icon: "lock", label: "catalog.closed" },
        unscheduled: { family: "info", icon: "calendar-off", label: "catalog.notScheduled" },
    } as const;

    function date(state: Availability): string {
        if (state.kind === "open") return state.until ? t("catalog.until", { at: state.until }) : "";
        return state.kind === "upcoming" ? t("catalog.opensOn", { at: state.opens }) : "";
    }
</script>

<section aria-labelledby="catalog-title">
    <h1 id="catalog-title">{t("catalog.title")}</h1>
    {#if entries.length === 0}
        <p class="empty">{t("catalog.empty")}</p>
    {:else}
        <!-- Titles come from course content. Svelte inserts them as text, never as HTML (ADR-0023) -->
        <RowList items={entries} key={(entry) => entry.id} labelledBy="catalog-title" name="catalog">
            {#snippet row(entry)}
                {@const state = availability(entry, now)}
                {@const badge = BADGES[state.kind]}
                <button type="button" class="main" disabled={entry.access === null} onclick={() => onOpen(entry)}>
                    {entry.title}
                </button>
                <span class="meta">
                    <span class="date">{date(state)}</span>
                    <Badge family={badge.family} icon={badge.icon} label={t(badge.label)} />
                </span>
                {#if onResults}
                    <Button variant="ghost" icon="table" aria-label={t("catalog.resultsOf", { title: entry.title })} onclick={() => onResults(entry)}>
                        {t("catalog.results")}
                    </Button>
                {/if}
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
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: var(--space-1) var(--space-3);
    }

    .date {
        color: var(--text-2);
        font-variant-numeric: tabular-nums;
        white-space: nowrap;
    }

    /* The status first, on a line of its own under the title, so every row reads the same whatever its length */
    @media (width < 40rem) {
        .meta {
            order: 1;
            flex: 1 0 100%;
            flex-direction: row-reverse;
            justify-content: flex-end;
            padding: 0 0 var(--space-2) var(--space-3);
        }
    }
</style>
