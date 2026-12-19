<script lang="ts">
    import type { ResultRow } from "@pals/contracts/ResultRow";
    import { results, resultsFile, type Failure } from "@pals/ui/api";
    import { onMount } from "svelte";
    import Alert from "./lib/Alert.svelte";
    import Badge from "./lib/Badge.svelte";
    import Icon from "./lib/Icon.svelte";
    import { follow } from "./lib/follow.ts";
    import type { Translate } from "./lib/i18n.ts";
    import { failureText, gradeText, isSignedOut, isTransient } from "./lib/messages.ts";
    import { changed, stagger } from "./lib/motion.ts";
    import { changedRows, groupOf, person, reorder, rowKey, rowValue, sortGrades, type Order } from "./lib/results.ts";

    let {
        t,
        space,
        activity,
        title,
        grades,
        onSignedOut,
    }: {
        t: Translate;
        space: string;
        activity: string;
        title: string;
        /** As first read; this screen keeps them current from then on */
        grades: ResultRow[];
        onSignedOut: () => void;
    } = $props();

    const COLUMNS = [
        { column: "account", label: "results.account" },
        { column: "group", label: "results.group" },
        { column: "grade", label: "results.grade" },
    ] as const;
    const SORT_ICONS = { ascending: "arrow-up", descending: "arrow-down" } as const;
    const BADGES = {
        pending: { family: "info", icon: "circle-dot" },
        absent: { family: "info", icon: "circle-minus" },
        ungraded: { family: "info", icon: "circle-slash" },
        "not-joined": { family: "info", icon: "clock" },
        conflict: { family: "warning", icon: "circle-alert" },
    } as const;
    const UNKNOWN = { family: "warning", icon: "circle-alert" } as const;

    // Overwritten by each read that brings a change
    let current = $derived(grades);
    let readAt = new Date();
    let order: Order = $state({ column: "account", direction: "ascending" });
    const rows = $derived(sortGrades(current, order, document.documentElement.lang));
    // Beside the table, the last change or why the grades are no longer current
    let note: { kind: "news" | "stale"; text: string } = $state({ kind: "news", text: "" });

    const staleText = (failure: Failure) =>
        t("results.stale", { at: readAt, reason: failureText(t, failure, { 403: "results.forbidden", 404: "activity.notFound" }) });

    onMount(() =>
        follow(
            () => results(space, activity),
            (outcome) => {
                if (!outcome.ok) {
                    if (isSignedOut(outcome.failure)) onSignedOut();
                    else note = { kind: "stale", text: staleText(outcome.failure) };
                    return isTransient(outcome.failure) ? "again" : "stop";
                }
                if (note.kind === "stale") note = { kind: "news", text: "" };
                readAt = new Date();
                const count = changedRows(current, outcome.value);
                if (count > 0) {
                    current = outcome.value;
                    note = { kind: "news", text: t("results.changed", { count, at: readAt }) };
                }
                return "again";
            },
        ),
    );
</script>

<section aria-labelledby="results-title">
    <h1 id="results-title">{t("results.title", { title })}</h1>
    <div class="tools">
        <a class="download" href={resultsFile(space, activity)} download><Icon name="download" />{t("results.download")}</a>
        <div class="note">
            {#if note.kind === "stale"}<Alert text={note.text} />{/if}
            <p aria-live="polite">{note.kind === "news" ? note.text : ""}</p>
        </div>
    </div>

    {#if rows.length === 0}
        <p class="empty">{t("results.empty")}</p>
    {:else}
        <table aria-labelledby="results-title">
            <thead>
                <tr>
                    {#each COLUMNS as { column, label } (column)}
                        {@const direction = order.column === column ? order.direction : undefined}
                        <th scope="col" class={column} aria-sort={direction}>
                            <button type="button" class="press" onclick={() => (order = reorder(order, column))}>
                                {t(label)}
                                <Icon name={direction ? SORT_ICONS[direction] : "chevrons-up-down"} size="small" />
                            </button>
                        </th>
                    {/each}
                </tr>
            </thead>
            <tbody {@attach stagger(`results:${activity}`)}>
                {#each rows as row (rowKey(row))}
                    {@const group = groupOf(row)}
                    <tr {@attach changed(rowValue(row))}>
                        <th scope="row" class="account">
                            {#if row.kind === "member" && row.name !== null}<span class="name">{row.name}</span>
                                <span class="id">{row.subject}</span>{:else}{person(row)}{/if}
                        </th>
                        <td class="group">
                            {#if group === null}<span class="none">{t("results.noGroup")}</span>{:else}<code>{group}</code>{/if}
                        </td>
                        <td class="grade">
                            {#if row.status === "graded"}
                                {gradeText(t, row)}
                            {:else}
                                {@const badge = BADGES[row.status] ?? UNKNOWN}
                                <Badge family={badge.family} icon={badge.icon} label={gradeText(t, row)} />
                            {/if}
                        </td>
                    </tr>
                {/each}
            </tbody>
        </table>
    {/if}
</section>

<style>
    /* Three columns at most, since any wider puts a grade too far from its account to read across */
    section {
        max-width: 60rem;
    }

    .tools {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: var(--space-1) var(--space-4);
        min-height: var(--size-control);
        margin-bottom: var(--space-2);
    }

    .download {
        display: inline-flex;
        align-items: center;
        gap: var(--space-2);
        min-height: var(--size-hit);
    }

    /* Its line is kept while empty, narrow screens included, so the table never moves when a note comes */
    .note {
        display: flex;
        flex: 1 1 14rem;
        justify-content: flex-end;
        min-height: 1lh;
        font-variant-numeric: tabular-nums;
    }

    .note p,
    .empty {
        margin: 0;
        color: var(--text-2);
    }

    /* Separate borders, because collapsed ones do not follow a sticky header */
    table {
        width: 100%;
        border: var(--border-width) solid var(--border);
        border-radius: var(--radius-md);
        border-spacing: 0;
        background: var(--surface-1);
    }

    th,
    td {
        height: var(--size-row);
        padding: var(--space-1) var(--space-2);
        text-align: start;
    }

    thead th {
        position: sticky;
        top: 0;
        z-index: 1;
        padding: 0;
        border-bottom: var(--border-width) solid var(--border);
        background: var(--surface-2);
    }

    thead button {
        display: flex;
        align-items: center;
        gap: var(--space-1);
        width: 100%;
        height: var(--size-row);
        padding: 0 var(--space-2);
        border: 0;
        border-radius: inherit;
        background: none;
        color: var(--text-2);
        font-weight: var(--weight-medium);
        cursor: pointer;
    }

    /* Inside the cell, because the window's edge would cut the ring of a stuck header */
    thead button:focus-visible {
        outline-offset: calc(-1 * var(--focus-width));
    }

    [aria-sort] button {
        color: var(--text-1);
    }

    @media (hover: hover) and (pointer: fine) {
        thead button:hover {
            background: var(--surface-3);
            color: var(--text-1);
        }
    }

    /* Concentric with the table, its radius minus the border, with no padding between */
    thead th:first-child {
        border-start-start-radius: calc(var(--radius-md) - var(--border-width));
    }

    thead th:last-child {
        border-start-end-radius: calc(var(--radius-md) - var(--border-width));
    }

    tbody tr:last-child > :first-child {
        border-end-start-radius: calc(var(--radius-md) - var(--border-width));
    }

    tbody tr:last-child > :last-child {
        border-end-end-radius: calc(var(--radius-md) - var(--border-width));
    }

    tbody tr:not(:last-child) > * {
        border-bottom: var(--border-width) solid var(--border);
    }

    tbody .account {
        font-family: var(--font-code);
        font-weight: var(--weight-medium);
        overflow-wrap: anywhere;
    }

    /* A name reads as text; the identifier beside it stays in the code font like every account */
    tbody .name {
        font-family: var(--font-ui);
    }

    .none,
    .id {
        color: var(--text-2);
    }

    .grade {
        width: 35%;
        text-align: end;
        font-variant-numeric: tabular-nums;
        white-space: nowrap;
    }

    /* The arrow before the label, whose end stays above the grades' */
    .grade button {
        flex-direction: row-reverse;
    }

    /* The fallback for a newer status is a sentence */
    .grade :global(.badge) {
        white-space: normal;
        text-align: start;
    }

    .group {
        width: 25%;
    }
</style>
