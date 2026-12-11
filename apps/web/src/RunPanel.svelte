<script lang="ts">
    import type { BuildResult } from "@log791/contracts/BuildResult";
    import type { CaseResult } from "@log791/contracts/CaseResult";
    import type { Run } from "@log791/contracts/Run";
    import type { VisibleCase } from "@log791/contracts/VisibleCase";
    import Badge from "./lib/Badge.svelte";
    import CodeBlock from "./lib/CodeBlock.svelte";
    import Icon from "./lib/Icon.svelte";
    import RollingNumber from "./lib/RollingNumber.svelte";
    import { caseLook, isPeak, runLook } from "./lib/badges.ts";
    import type { IconName } from "./lib/icons.ts";
    import type { Translate } from "./lib/i18n.ts";
    import { buildText, caseText, runText } from "./lib/messages.ts";
    import { reveal } from "./lib/scrollable.ts";
    import { firstFailure, pipeline, visibleCount, type StepState } from "./lib/pipeline.ts";

    // The newest run: its steps, then what each visible test gave (ADR-0030)
    let {
        t,
        run,
        build,
        results,
        visible,
        submitted,
    }: {
        t: Translate;
        run: Run | undefined;
        build: BuildResult | undefined;
        results: readonly CaseResult[];
        /** By position (ADR-0008); empty when they cannot be read, and each result then shows only its output */
        visible: readonly VisibleCase[];
        /** The run submitted from this screen: only its verdict is news, not one found in the history */
        submitted: string | null;
    } = $props();

    const STEP_ICONS = {
        todo: "circle",
        active: "circle-dot",
        passed: "check",
        failed: "x",
        stopped: "circle-slash",
    } as const satisfies Record<StepState, IconName>;

    const digits = new Intl.NumberFormat(document.documentElement.lang);
    const steps = $derived(run ? pipeline(run, build, results) : []);
    const count = $derived(run ? visibleCount(run, results, visible.length) : null);

    // The test the student picked in this run; until then, the first that does not pass
    let picked = $state<{ run: string; index: number } | null>(null);
    const index = $derived(picked && picked.run === run?.id && picked.index < results.length ? picked.index : firstFailure(results));
    const result = $derived(results.at(index));
    const declared = $derived(result ? visible.at(result.position) : undefined);

    const id = $props.id();
    let tabs: HTMLElement | undefined = $state();

    function pick(next: number) {
        if (!run) return;
        picked = { run: run.id, index: next };
    }

    function press(event: KeyboardEvent) {
        const last = results.length - 1;
        const next = { ArrowLeft: index === 0 ? last : index - 1, ArrowRight: index === last ? 0 : index + 1, Home: 0, End: last }[event.key];
        if (next === undefined) return;
        event.preventDefault();
        pick(next);
        tabs?.querySelectorAll<HTMLElement>("[role=tab]")[next]?.focus();
    }

    function caseName(shown: CaseResult): string {
        const verdict = caseText(t, shown.verdict);
        // The title is optional, and absent from a release published before titles
        const name = shown.kind === "test" ? shown.name : visible.at(shown.position)?.title;
        return name ? t("case.named", { name, verdict }) : t("case.numbered", { number: shown.position + 1, verdict });
    }
</script>

<section class="panel" aria-labelledby="{id}-title">
    <h2 id="{id}-title">{t("run.title")}</h2>

    <p class="verdict" role="status">
        {#if run}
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

    {#if steps.length > 0}
        <ol class="steps" class:late={run?.id === submitted} aria-label={t("steps.title")}>
            {#each steps as step (step.name)}
                <li class={step.state}>
                    <Icon name={STEP_ICONS[step.state]} size="small" />
                    {t(`step.${step.name}`)}
                    {#if step.name === "tests" && count}
                        <span class="count"><RollingNumber value={count.passed} format={digits} />/{digits.format(count.total)}</span>
                    {/if}
                    <span class="visually-hidden">{t(`step.state.${step.state}`)}</span>
                </li>
            {/each}
        </ol>
    {/if}

    {#if build && (build.outcome !== "built" || build.diagnostics !== "")}
        <div class="build">
            <h3>{t("build.title")}</h3>
            <Badge
                family={build.outcome === "built" ? "info" : build.outcome === "timed-out" ? "warning" : "danger"}
                icon={build.outcome === "built" ? "check" : build.outcome === "timed-out" ? "clock" : "x"}
                label={buildText(t, build.outcome)}
            />
        </div>
        {#if build.outcome !== "timed-out" && build.diagnostics !== ""}
            <CodeBlock text={build.diagnostics} />
            {#if build.truncated}<p class="note">{t("build.truncated")}</p>{/if}
        {/if}
    {/if}

    {#if result}
        <div class="tabs" role="tablist" aria-label={t("cases.title")} bind:this={tabs}>
            {#each results as each, position (each.position)}
                {@const look = caseLook(each.verdict)}
                <button
                    type="button"
                    class="press"
                    role="tab"
                    id="{id}-tab-{each.position}"
                    aria-selected={position === index}
                    aria-controls="{id}-case"
                    tabindex={position === index ? 0 : -1}
                    onclick={() => pick(position)}
                    onkeydown={press}
                    {@attach reveal(position === index, results.length)}
                >
                    <span class="look {look.family}"><Icon name={look.icon} size="small" /></span>{caseName(each)}
                </button>
            {/each}
        </div>
        <div class="case" id="{id}-case" role="tabpanel" aria-labelledby="{id}-tab-{result.position}">
            {#if result.kind === "test"}
                {#if result.verdict === "failed"}
                    <dl>
                        <div>
                            <dt>{t("case.message")}</dt>
                            <dd><CodeBlock text={result.message} /></dd>
                        </div>
                    </dl>
                {:else}
                    <p class="note">{caseName(result)}</p>
                {/if}
            {:else}
                <dl>
                    {#if declared}
                        <div>
                            <dt>{t("case.input")}</dt>
                            <dd><CodeBlock text={declared.input} /></dd>
                        </div>
                        <div>
                            <dt>{t("case.expected")}</dt>
                            <dd><CodeBlock text={declared.expected} /></dd>
                        </div>
                    {/if}
                    <div>
                        <dt>{t("case.actual")}</dt>
                        <dd>
                            {#if result.actual === ""}
                                <p class="note">{t("case.noOutput")}</p>
                            {:else}
                                <CodeBlock text={result.actual} />
                            {/if}
                            {#if result.truncated}<p class="note">{t("case.truncated")}</p>{/if}
                        </dd>
                    </div>
                </dl>
            {/if}
        </div>
    {/if}
</section>

<style>
    /* Tall enough for a run's steps and one short test: what is below does not move as they arrive */
    .panel {
        display: flex;
        flex-direction: column;
        gap: var(--space-3);
        min-height: 17rem;
        padding: var(--space-3);
        border: var(--border-width) solid var(--border);
        border-radius: var(--radius-md);
        background: var(--surface-2);
    }

    h2,
    h3 {
        margin: 0;
        font-size: var(--text-ui);
        font-weight: var(--weight-semibold);
    }

    h2 {
        font-size: var(--text-title-sm);
    }

    .verdict,
    .note {
        margin: 0;
    }

    .note,
    .none {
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

    .steps {
        display: flex;
        flex-wrap: wrap;
        gap: var(--space-1) var(--space-4);
        margin: 0;
        padding: 0;
        list-style: none;
        color: var(--text-2);
    }

    .steps li {
        display: inline-flex;
        align-items: center;
        gap: var(--space-1);
        white-space: nowrap;
    }

    /* A run judged sooner than this never shows its steps under way (spec D10) */
    .late {
        animation: state-in var(--dur-fast) var(--ease-out) 400ms backwards;
    }

    .steps .active {
        color: var(--text-1);
        font-weight: var(--weight-medium);
    }

    .steps .passed :global(.icon) {
        color: var(--success-fg);
    }

    .steps .failed :global(.icon) {
        color: var(--danger-fg);
    }

    .count {
        font-variant-numeric: tabular-nums;
    }

    .build {
        display: flex;
        align-items: center;
        gap: var(--space-2);
    }

    /* Padded, or the strip's own scrolling would cut the focus ring */
    .tabs {
        display: flex;
        gap: var(--space-1);
        margin: calc(-1 * var(--space-1));
        padding: var(--space-1);
        overflow-x: auto;
        scroll-snap-type: x proximity;
    }

    [role="tab"] {
        display: inline-flex;
        flex: none;
        align-items: center;
        gap: var(--space-2);
        height: var(--size-control);
        padding: 0 var(--space-2);
        border: var(--border-width) solid var(--border);
        border-radius: var(--radius-sm);
        background: var(--surface-1);
        white-space: nowrap;
        scroll-snap-align: start;
        cursor: pointer;
    }

    [aria-selected="true"] {
        border-color: var(--accent);
        background: var(--accent-subtle);
        color: var(--accent-text);
    }

    .look {
        display: inline-flex;
    }

    @media (hover: hover) and (pointer: fine) {
        [role="tab"][aria-selected="false"]:hover {
            background: var(--surface-3);
        }
    }

    dl {
        display: grid;
        grid-template-columns: repeat(auto-fit, minmax(min(12rem, 100%), 1fr));
        gap: var(--space-3);
        margin: 0;
    }

    /* Two columns: the expected output and the student's side by side, what comes before on its own line */
    @media (width < 40rem) {
        dl {
            grid-template-columns: repeat(2, minmax(0, 1fr));
        }

        dl > :first-child:nth-last-child(odd) {
            grid-column: 1 / -1;
        }
    }

    dt {
        margin-bottom: var(--space-1);
        color: var(--text-2);
    }

    dd {
        margin: 0;
    }

    @media (prefers-reduced-motion: reduce) {
        .peak {
            animation-name: state-in;
        }
    }
</style>
