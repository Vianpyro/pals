<script lang="ts" module>
    import { CODE } from "./lib/split.ts";

    // The code's share beside its results, kept from one exercise to the next
    let kept = CODE.start;
</script>

<script lang="ts">
    import type { Access } from "@pals/contracts/Access";
    import type { Draft } from "@pals/contracts/Draft";
    import type { Run } from "@pals/contracts/Run";
    import type { VisibleCase } from "@pals/contracts/VisibleCase";
    import { draft, history, progress, saveDraft, submit, visibleCases, type Failure } from "@pals/ui/api";
    import { onMount } from "svelte";
    import { Spring } from "svelte/motion";
    import ResultsDrawer from "./ResultsDrawer.svelte";
    import Alert from "./lib/Alert.svelte";
    import Badge from "./lib/Badge.svelte";
    import Button from "./lib/Button.svelte";
    import CodeBlock from "./lib/CodeBlock.svelte";
    import CodeField from "./lib/CodeField.svelte";
    import Divider from "./lib/Divider.svelte";
    import FocusToggle from "./lib/FocusToggle.svelte";
    import Icon from "./lib/Icon.svelte";
    import Markdown from "./lib/Markdown.svelte";
    import RowList from "./lib/RowList.svelte";
    import SplitPane from "./lib/SplitPane.svelte";
    import { judged, runLook } from "./lib/badges.ts";
    import type { Builds, Cases } from "./lib/cases.ts";
    import { Autosave, type SaveState } from "./lib/draft.ts";
    import type { Translate } from "./lib/i18n.ts";
    import { drawerOf, hasFocus, START, withCode, withDrawer, type Layout, type Tab } from "./lib/layout.ts";
    import { failureText, isSignedOut, runLabel, saveText } from "./lib/messages.ts";
    import { changed } from "./lib/motion.ts";
    import { scrollable } from "./lib/scrollable.ts";
    import { codeWork, LANGUAGE, sourceOf } from "./lib/work.ts";

    let {
        t,
        space,
        live,
        builds,
        cases,
        streaming,
        activity,
        access,
        id,
        title,
        statement,
        onSignedOut,
    }: {
        t: Translate;
        space: string;
        /** The runs as the event stream last told them, by id (App.svelte) */
        live: Record<string, Run>;
        /** The build the event stream reported, by run (App.svelte) */
        builds: Builds;
        /** The visible cases the event stream reported, by run (App.svelte) */
        cases: Cases;
        /** False once the stream stopped for good, and this page then polls (ADR-0008) */
        streaming: boolean;
        /** The activity the exercise is read through (ADR-0044) */
        activity: string;
        /** Read only once the activity has closed and leaves it to be read (ADR-0044) */
        access: Access;
        id: string;
        title: string;
        statement: string;
        onSignedOut: () => void;
    } = $props();

    const POLL_MS = 1000;
    const MODIFIER = /Mac|iP(hone|ad|od)/.test(navigator.platform) ? "⌘" : "Ctrl";

    let runs: Run[] = $state([]);
    // The history as last read, each run replaced by what the stream told of it since
    const told = $derived(runs.map((run) => live[run.id] ?? run));
    // The stream replays only the latest run of each exercise (ADR-0030)
    const newest = $derived(told.at(0));
    let visible: VisibleCase[] = $state([]);
    let submitted: string | null = $state(null);
    // Null until the server's copy arrives, which would replace anything typed before
    let source: string | null = $state(null);
    let sending = $state(false);
    let draftState = $state<SaveState>({ kind: "blank" });
    let saver: Autosave | undefined;
    let form = $state<HTMLFormElement>();

    let layout = $state<Layout>(START);
    let tab = $state<Tab>("latest");
    const split = new Spring(kept, { stiffness: 0.2, damping: 0.85 });
    let halves: HTMLElement;
    const shown = $derived(layout.kind === "split" ? "both" : layout.pane === "statement" ? "start" : "end");

    // Each failure is told where it happened (spec D36)
    let unread: string | null = $state(null);
    let refusal: string | null = $state(null);
    let historyProblem: string | null = $state(null);
    const draftProblem = $derived(
        draftState.kind === "failed" ? failureText(t, draftState.failure, { 403: "exercise.notOpen", 422: "draft.tooLarge" }) : unread,
    );

    const historyText = (failure: Failure) =>
        failure.kind === "status" ? t("exercise.historyUnavailable", { status: failure.status }) : failureText(t, failure);

    async function showHistory() {
        const outcome = await history(space, activity, id);
        if (outcome.ok) {
            runs = outcome.value;
            historyProblem = null;
        } else if (isSignedOut(outcome.failure)) onSignedOut();
        else historyProblem = historyText(outcome.failure);
    }

    async function showCases() {
        const outcome = await visibleCases(space, activity, id);
        if (!outcome.ok && isSignedOut(outcome.failure)) return onSignedOut();
        visible = outcome.ok ? outcome.value : [];
    }

    function showDraftState(state: SaveState) {
        // Shown beside the code once only, or each new try would interrupt the reading again
        if (state.kind !== draftState.kind && (state.kind === "failed" || state.kind === "conflict")) layout = withCode(layout);
        draftState = state;
        if (state.kind === "failed" && isSignedOut(state.failure)) onSignedOut();
    }

    async function openDraft() {
        const outcome = await draft(space, activity, id);
        if (!outcome.ok && isSignedOut(outcome.failure)) return onSignedOut();
        if (!outcome.ok) unread = failureText(t, outcome.failure, { 403: "exercise.notOpen", 404: "exercise.notFound" });
        // Without the server's copy, start from revision 0 so a save over the one it holds shows both (ADR-0038)
        const start: Draft = outcome.ok ? outcome.value : { revision: 0, work: null };
        if (start.work) draftState = { kind: "saved" };
        // Nothing is typed in a closed activity, so nothing is saved
        if (access === "write") saver = new Autosave(start, (write) => saveDraft(space, activity, id, write), showDraftState);
        source = sourceOf(start.work);
    }

    function takeSaved() {
        if (saver) source = sourceOf(saver.takeTheirs());
    }

    /** Sends the draft now, before signing out or before another exercise reads its own (App.svelte) */
    export function flush() {
        return saver?.flush();
    }

    // Only when the event stream stopped for good (ADR-0008)
    async function poll(run: string) {
        for (;;) {
            const outcome = await progress(run);
            if (!outcome.ok) {
                historyProblem = failureText(t, outcome.failure);
                return;
            }
            const status = outcome.value;
            runs = runs.map((known) => (known.id === run ? { id: run, kind: known.kind, enqueued_at: known.enqueued_at, ...status } : known));
            if (runs.every((known) => known.id !== run || judged(known))) return;
            await new Promise((resolve) => setTimeout(resolve, POLL_MS));
        }
    }

    async function send(event: SubmitEvent) {
        event.preventDefault();
        if (sending || source === null) return;
        sending = true;
        refusal = null;
        // Switched at the click, because opening on the answer would move the code under a student typing again
        tab = "latest";
        layout = withDrawer(layout, "open");
        // The submitted code is also the draft to find again; the submission does not wait for it
        void saver?.flush();
        const outcome = await submit({ space, activity, exercise: id, work: codeWork(source) });
        sending = false;
        if (!outcome.ok) {
            if (isSignedOut(outcome.failure)) return onSignedOut();
            refusal = failureText(t, outcome.failure, { 403: "exercise.notOpen", 404: "exercise.notFound", 422: "submission.invalid" });
            return;
        }
        // Accepted by the server, so shown at once even if the history cannot be read again
        submitted = outcome.value.id;
        runs = [{ id: submitted, kind: "check", enqueued_at: new Date().toISOString(), state: "waiting" }, ...runs];
        await showHistory();
        if (!streaming) await poll(outcome.value.id);
    }

    onMount(() => {
        void showHistory();
        void showCases();
        void openDraft();
        return () => void saver?.close();
    });
</script>

<SplitPane label={t("exercise.divider")} hint={t("exercise.dividerHint")} {shown}>
    {#snippet start()}
        <section class="statement" aria-labelledby="exercise-title">
            <div class="heading">
                <h1 id="exercise-title">{title}</h1>
                <FocusToggle {t} pane="statement" bind:layout />
            </div>
            <div class="text" role="group" aria-labelledby="exercise-title" {@attach scrollable(statement)}>
                <Markdown source={statement} />
            </div>
        </section>
    {/snippet}
    {#snippet end()}
        <div class="work" class:alone={hasFocus(layout, "code")} class:split={layout.kind === "split"}>
            <div class="halves {drawerOf(layout)}" bind:this={halves} style:--split={split.current}>
                <div class="code" class:aside={hasFocus(layout, "results")}>
                    {#if access === "read"}
                        <!-- Code that is only shown is a code block, never a read-only editor (DESIGN.md) -->
                        <section class="kept" aria-labelledby="kept-code">
                            <div class="bar">
                                <span id="kept-code" class="name">{t("exercise.source", { language: LANGUAGE })}</span>
                                <FocusToggle {t} pane="code" bind:layout />
                            </div>
                            <p class="notice"><Icon name="eye" />{t("exercise.readOnly")}</p>
                            {#if source === null}
                                <div class="reading" aria-busy="true"></div>
                            {:else if source}
                                <CodeBlock text={source} language={LANGUAGE} />
                            {:else}
                                <p class="none">{t("exercise.noCode")}</p>
                            {/if}
                            {#if draftProblem}<Alert text={draftProblem} />{/if}
                        </section>
                    {:else}
                        <form bind:this={form} onsubmit={send}>
                            <CodeField
                                {t}
                                label={t("exercise.source", { language: LANGUAGE })}
                                language={LANGUAGE}
                                describedBy="draft-state"
                                bind:source
                                onedit={(typed) => saver?.edit(codeWork(typed))}
                                onsubmit={() => form?.requestSubmit()}
                            >
                                {#snippet tools()}<FocusToggle {t} pane="code" bind:layout />{/snippet}
                            </CodeField>
                            {#if draftProblem}<Alert text={draftProblem} />{/if}
                            <div class="actions">
                                <Button variant="primary" type="submit">{t("exercise.submit")}</Button>
                                <span class="shortcut" aria-hidden="true"><kbd>{MODIFIER}</kbd> <kbd>{t("exercise.enterKey")}</kbd></span>
                                <p id="draft-state">{source === null ? "" : saveText(t, draftState)}</p>
                            </div>
                            {#if refusal}<Alert text={refusal} />{/if}
                        </form>
                    {/if}

                    {#if draftState.kind === "conflict"}
                        <!-- Both versions shown, nothing replaced until the student chooses (ADR-0038) -->
                        <section class="conflict" aria-labelledby="conflict-title">
                            <h2 id="conflict-title">{t("draft.conflictTitle")}</h2>
                            <Alert text={t("draft.conflict")} />
                            <p>{t("draft.conflictHelp")}</p>
                            <figure aria-labelledby="saved-version">
                                <figcaption id="saved-version">{t("draft.savedVersion")}</figcaption>
                                <CodeBlock text={sourceOf(draftState.current.work)} language={LANGUAGE} />
                            </figure>
                            <div class="actions">
                                <Button variant="secondary" onclick={() => saver?.keepMine()}>{t("draft.keepMine")}</Button>
                                <Button variant="secondary" onclick={takeSaved}>{t("draft.takeSaved")}</Button>
                            </div>
                        </section>
                    {/if}
                </div>

                <div class="between">
                    <Divider
                        label={t("exercise.codeDivider")}
                        hint={t("exercise.dividerHint")}
                        range={CODE}
                        {split}
                        bounds={() => halves.getBoundingClientRect()}
                        onsettle={(target) => (kept = target)}
                    />
                </div>

                <ResultsDrawer
                    {t}
                    run={newest}
                    build={newest && builds[newest.id]}
                    results={(newest && cases[newest.id]) ?? []}
                    {visible}
                    {submitted}
                    problem={historyProblem}
                    bind:layout
                    bind:tab
                >
                    {#snippet history(labelledBy)}
                        {#if told.length > 0}
                            <RowList items={told} key={(run) => run.id} {labelledBy} name="history:{activity}:{id}">
                                {#snippet row(run)}
                                    {@const look = runLook(run)}
                                    <span class="run" {@attach changed(run.state)}>
                                        <span class="label"><Badge family={look.family} icon={look.icon} label={runLabel(t, run)} /></span>
                                        <time datetime={run.enqueued_at}>{t("exercise.runAt", { at: new Date(run.enqueued_at) })}</time>
                                    </span>
                                {/snippet}
                            </RowList>
                        {:else if !historyProblem}
                            <p class="none">{t("run.none")}</p>
                        {/if}
                    {/snippet}
                </ResultsDrawer>
            </div>
        </div>
    {/snippet}
</SplitPane>

<style>
    .heading {
        display: flex;
        align-items: flex-start;
        justify-content: space-between;
        gap: var(--space-3);
        margin-bottom: var(--space-4);
    }

    h1 {
        margin: 0;
    }

    /* A formula never wraps, so a long one scrolls here instead of the page */
    .text {
        overflow-x: auto;
    }

    @media (width >= 60rem) {
        .statement {
            max-height: calc(100dvh - 2 * var(--space-4));
            overflow-y: auto;
        }
    }

    .halves,
    .code,
    form,
    .kept,
    .conflict {
        display: flex;
        flex-direction: column;
    }

    .halves,
    .code {
        gap: var(--space-4);
    }

    .between {
        display: none;
    }

    form,
    .kept,
    .conflict {
        gap: var(--space-2);
    }

    /* As the editor's heading, so the code stays where the student left it */
    .bar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        column-gap: var(--space-3);
    }

    .name {
        margin-inline-end: auto;
        font-weight: var(--weight-medium);
    }

    .notice {
        display: flex;
        gap: var(--space-2);
        margin: 0;
        color: var(--text-2);
    }

    .notice :global(.icon) {
        flex: none;
        margin-top: calc((1lh - var(--size-icon)) / 2);
    }

    .kept {
        --code-height: clamp(14lh, 45dvh, 36lh);
    }

    .reading {
        height: var(--code-height);
        border: var(--border-width) solid var(--border);
        border-radius: var(--radius-sm);
        background: var(--surface-2);
    }

    h2 {
        margin: 0;
        font-size: var(--text-title-sm);
        font-weight: var(--weight-semibold);
    }

    .actions {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: var(--space-2);
    }

    #draft-state {
        margin: 0 0 0 auto;
        color: var(--text-2);
    }

    .shortcut {
        color: var(--text-2);
    }

    kbd {
        padding: var(--space-half) var(--space-1);
        border-radius: var(--radius-xs);
        background: var(--surface-3);
        font-size: var(--text-caption);
    }

    /* A touch screen has no such keys */
    @media (pointer: coarse) {
        .shortcut {
            display: none;
        }
    }

    .conflict {
        padding: var(--space-3);
        border: var(--border-width) solid var(--border);
        border-radius: var(--radius-md);
        background: var(--surface-2);
    }

    .conflict p,
    figure {
        margin: 0;
    }

    figcaption {
        margin-bottom: var(--space-1);
        font-weight: var(--weight-medium);
    }

    .none {
        margin: 0;
        color: var(--text-2);
    }

    .run {
        display: flex;
        flex: 1;
        align-items: center;
        gap: var(--space-3);
        min-height: var(--size-row);
        padding: 0 var(--space-2);
        border-radius: inherit;
    }

    /* The times line up whatever the status before them */
    .label {
        min-width: 8rem;
    }

    time {
        color: var(--text-2);
        font-variant-numeric: tabular-nums;
    }

    @container workbench (min-height: 0) {
        .statement {
            display: flex;
            flex-direction: column;
            height: 100%;
            max-height: none;
            overflow: visible;
        }

        .text {
            flex: 1;
            min-height: 0;
            overflow: auto;
        }

        .work,
        .halves {
            height: 100%;
        }

        /* Once open, the results take as much room as the code */
        .code,
        .halves > :global(.open),
        form,
        .kept,
        .conflict {
            flex: 1 1 0;
            min-height: 0;
        }

        /* The code fills what the editor would */
        .kept {
            --code-height: none;
        }

        .kept > :global(pre),
        .reading {
            flex: 1;
            min-height: 0;
        }

        .conflict {
            overflow-y: auto;
        }

        .aside {
            display: none;
        }

        /* Beside the code where height is scarcer than width. ResultsDrawer reads this name too (spec D62) */
        .alone {
            container: beside / inline-size;
        }
    }

    /* A 21:9 screen has the width for three. Measured on the workbench so a 16:9 one under a browser's bars does not count,
       and in pixels because a container's rem is the page's 13 px, not the 16 px of @media */
    @container workbench (width >= 2208px) and (aspect-ratio > 12/5) {
        .split {
            container: beside / inline-size;
        }
    }

    @container beside (min-width: 0) {
        .halves {
            display: grid;
            grid-template-rows: minmax(0, 1fr);
        }

        .halves.folded {
            grid-template-columns: minmax(0, 1fr) calc(var(--size-control) + 2 * (var(--space-1) + var(--border-width)));
        }

        .halves.open {
            grid-template-columns: minmax(0, calc(var(--split) * 1%)) var(--space-6) minmax(0, 1fr);
            gap: 0;
        }

        .open .between {
            display: contents;
        }
    }
</style>
