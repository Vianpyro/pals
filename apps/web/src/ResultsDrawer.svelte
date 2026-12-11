<script lang="ts">
    import type { BuildResult } from "@log791/contracts/BuildResult";
    import type { CaseResult } from "@log791/contracts/CaseResult";
    import type { Run } from "@log791/contracts/Run";
    import type { VisibleCase } from "@log791/contracts/VisibleCase";
    import type { Snippet } from "svelte";
    import RunPanel from "./RunPanel.svelte";
    import Alert from "./lib/Alert.svelte";
    import FocusToggle from "./lib/FocusToggle.svelte";
    import Icon from "./lib/Icon.svelte";
    import IconButton from "./lib/IconButton.svelte";
    import { isPeak, judged, runLook } from "./lib/badges.ts";
    import type { Translate } from "./lib/i18n.ts";
    import { drawerOf, withDrawer, type Layout, type Tab } from "./lib/layout.ts";
    import { runLabel, runText } from "./lib/messages.ts";

    // The newest run's verdict, always in sight; under it, once open, its details or the earlier runs.
    // A bar under the code, or a column beside it, then folded to a rail (Exercise.svelte)
    let {
        t,
        run,
        build,
        results,
        visible,
        submitted,
        problem,
        history,
        layout = $bindable(),
        tab = $bindable(),
    }: {
        t: Translate;
        run: Run | undefined;
        build: BuildResult | undefined;
        results: readonly CaseResult[];
        visible: readonly VisibleCase[];
        /** The run submitted from this screen: only its verdict is news, not one found in the history */
        submitted: string | null;
        /** Why the runs, or their progress, could not be read */
        problem: string | null;
        /** Given the id of what names the list */
        history: Snippet<[string]>;
        layout: Layout;
        tab: Tab;
    } = $props();

    const TABS = [
        { name: "latest", label: "run.title", icon: "list-checks" },
        { name: "history", label: "exercise.history", icon: "history" },
    ] as const;

    const id = $props.id();
    const open = $derived(drawerOf(layout) === "open");
    // Folded, the bar must not pass off runs that could not be read as no run, or as one still judged
    const stuck = $derived(!open && !(run && judged(run)) ? problem : null);
    let tabs: HTMLElement;

    function choose(name: Tab) {
        tab = name;
        layout = withDrawer(layout, "open");
    }

    function press(event: KeyboardEvent) {
        const index = TABS.findIndex(({ name }) => name === tab);
        const next = { ArrowLeft: 1 - index, ArrowRight: 1 - index, Home: 0, End: 1 }[event.key];
        if (next === undefined) return;
        event.preventDefault();
        choose(TABS[next].name);
        tabs.querySelectorAll<HTMLElement>("[role=tab]")[next]?.focus();
    }
</script>

<section class="drawer" class:open aria-label={t("drawer.title")}>
    <div class="bar">
        <div class="tabs" role="tablist" aria-label={t("drawer.title")} bind:this={tabs}>
            {#each TABS as { name, label, icon } (name)}
                <button
                    type="button"
                    class="press"
                    role="tab"
                    id="{id}-{name}"
                    aria-selected={name === tab}
                    aria-controls={open ? `${id}-body` : undefined}
                    tabindex={name === tab ? 0 : -1}
                    onclick={() => choose(name)}
                    onkeydown={press}
                >
                    <Icon name={icon} />{t(label)}
                </button>
            {/each}
        </div>
        <p class="verdict" role="status">
            {#if stuck}
                <span class="state danger"><Icon name="circle-alert" />{stuck}</span>
            {:else if run}
                {@const look = runLook(run)}
                {#key `${run.id} ${run.state}`}
                    <span class="state {look.family}" class:peak={run.id === submitted && isPeak(run)}>
                        <Icon name={look.icon} />{runText(t, run, build)}
                    </span>
                {/key}
            {:else}
                <span class="none">{t("run.none")}</span>
            {/if}
        </p>
        <!-- The verdict above says it in full -->
        <p class="rail" aria-hidden="true">
            <span class="name">{t("drawer.title")}</span>
            {#if stuck}
                <span class="state danger"><Icon name="circle-alert" />{t("drawer.unread")}</span>
            {:else if run}
                {@const look = runLook(run)}
                <span class="state {look.family}"><Icon name={look.icon} />{runLabel(t, run)}</span>
            {/if}
        </p>
        <div class="tools">
            <FocusToggle {t} pane="results" bind:layout />
            <IconButton
                icon="chevron-right"
                label={t("drawer.show")}
                toggle={{ kind: "expanded", on: open }}
                onclick={() => (layout = withDrawer(layout, open ? "folded" : "open"))}
            />
        </div>
    </div>

    {#if open}
        <div class="body" id="{id}-body" role="tabpanel" aria-labelledby="{id}-{tab}" tabindex="0">
            {#if problem}<Alert text={problem} />{/if}
            {#if tab === "history"}
                {@render history(`${id}-${tab}`)}
            {:else if run}
                <RunPanel {t} {run} {build} {results} {visible} {submitted} />
            {:else}
                <p class="none">{t("run.empty")}</p>
            {/if}
        </div>
    {/if}
</section>

<style>
    .drawer {
        container: drawer / inline-size;
        border: var(--border-width) solid var(--border);
        border-radius: var(--radius-md);
        background: var(--surface-2);
    }

    .bar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: var(--space-1) var(--space-3);
        padding: var(--space-1);
    }

    .tabs,
    .tools {
        display: flex;
        flex: none;
        gap: var(--space-1);
    }

    /* Concentric: the drawer's radius minus the bar's padding and the border */
    [role="tab"] {
        display: inline-flex;
        align-items: center;
        gap: var(--space-2);
        height: var(--size-control);
        padding: 0 var(--space-2);
        border: 0;
        border-radius: var(--radius-in-menu);
        background: transparent;
        color: var(--text-2);
        font-weight: var(--weight-medium);
        white-space: nowrap;
        cursor: pointer;
    }

    .open [aria-selected="true"] {
        background: var(--surface-3);
        color: var(--text-1);
    }

    @media (hover: hover) and (pointer: fine) {
        [role="tab"]:hover {
            color: var(--text-1);
        }
    }

    .verdict {
        display: flex;
        flex: 1;
        min-width: 0;
        margin: 0;
    }

    /* In pixels: a container's rem is the page's 13 px, not the 16 px of @media */
    @container drawer (width < 640px) {
        .tabs {
            flex: 1;
        }

        .verdict {
            flex-basis: 100%;
            order: 1;
            padding: 0 var(--space-2) var(--space-1);
        }
    }

    /* The names alone fill the bar */
    @container drawer (width < 420px) {
        [role="tab"] > :global(.icon) {
            display: none;
        }
    }

    .rail {
        display: none;
    }

    .none {
        margin: 0;
        color: var(--text-2);
    }

    .state {
        display: inline-flex;
        align-items: center;
        gap: var(--space-2);
        font-weight: var(--weight-medium);
        transform-origin: left;
        animation: state-in var(--dur-fast) var(--ease-out);
    }

    .success {
        color: var(--success-fg);
    }

    .danger {
        color: var(--danger-fg);
    }

    .warning {
        color: var(--warning-fg);
    }

    .info {
        color: var(--info-fg);
    }

    @keyframes state-in {
        from {
            opacity: 0;
        }
    }

    /* Once, and only for a definitive success (spec D9, D13) */
    .peak {
        animation: peak var(--dur-slow) var(--ease-out);
    }

    @keyframes peak {
        from {
            opacity: 0;
        }

        50% {
            transform: scale(1.03);
        }
    }

    @media (prefers-reduced-motion: reduce) {
        .peak {
            animation-name: state-in;
        }
    }

    .body {
        display: flex;
        flex-direction: column;
        gap: var(--space-3);
        padding: var(--space-3);
        border-top: var(--border-width) solid var(--border);
        animation: state-in var(--dur-fast) var(--ease-out);
    }

    /* Inside, or the drawer's edge would cut it */
    .body:focus-visible {
        outline-offset: calc(-1 * var(--focus-width));
    }

    @container workbench (min-height: 0) {
        .drawer {
            display: flex;
            flex-direction: column;
            min-height: 0;
        }

        .bar {
            flex: none;
        }

        .body {
            flex: 1;
            min-height: 0;
            overflow-y: auto;
        }
    }

    @container beside (min-width: 0) {
        /* It opens to the left, and folds to the right */
        .tools :global(button[aria-expanded="false"] .icon) {
            transform: rotate(180deg);
        }

        .tools :global(button[aria-expanded="true"] .icon) {
            transform: none;
        }

        .drawer:not(.open) {
            position: relative;

            .bar {
                flex: 1;
                flex-flow: column nowrap;
                min-height: 0;
            }

            .tabs,
            .tools > :global(.toggle) {
                display: none;
            }

            .tools {
                order: -1;
            }

            /* The whole rail opens it */
            .tools :global(button)::after {
                content: "";
                position: absolute;
                inset: 0;
                border-radius: var(--radius-md);
            }

            /* Scaled by the press, the button would hold that area itself, and lose the click */
            .tools :global(button:active) {
                transform: none;
            }

            /* Still read out */
            .verdict {
                position: absolute;
                width: 1px;
                height: 1px;
                padding: 0;
                overflow: hidden;
                clip-path: inset(50%);
            }

            .rail {
                display: flex;
                gap: var(--space-3);
                min-height: 0;
                margin: 0;
                overflow: hidden;
                writing-mode: vertical-rl;
                white-space: nowrap;
            }

            .name {
                color: var(--text-2);
                font-weight: var(--weight-medium);
            }
        }
    }
</style>
