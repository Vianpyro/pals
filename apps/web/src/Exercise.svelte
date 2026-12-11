<script lang="ts">
    import type { Draft } from "@log791/contracts/Draft";
    import type { Run } from "@log791/contracts/Run";
    import type { VisibleCase } from "@log791/contracts/VisibleCase";
    import { draft, history, progress, saveDraft, submit, visibleCases, type Failure } from "@log791/ui/api";
    import { onMount } from "svelte";
    import RunPanel from "./RunPanel.svelte";
    import Alert from "./lib/Alert.svelte";
    import Badge from "./lib/Badge.svelte";
    import Button from "./lib/Button.svelte";
    import CodeBlock from "./lib/CodeBlock.svelte";
    import CodeField from "./lib/CodeField.svelte";
    import Markdown from "./lib/Markdown.svelte";
    import RowList from "./lib/RowList.svelte";
    import SplitPane from "./lib/SplitPane.svelte";
    import { runLook } from "./lib/badges.ts";
    import type { Builds, Cases } from "./lib/cases.ts";
    import { Autosave, type SaveState } from "./lib/draft.ts";
    import type { Translate } from "./lib/i18n.ts";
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
        /** False once the stream stopped for good: then this page polls (ADR-0008) */
        streaming: boolean;
        /** The activity the exercise is read through (ADR-0044) */
        activity: string;
        id: string;
        title: string;
        statement: string;
        onSignedOut: () => void;
    } = $props();

    const POLL_MS = 1000;
    const MODIFIER = /Mac|iP(hone|ad|od)/.test(navigator.platform) ? "⌘" : "Ctrl";

    let runs: Run[] = $state([]);
    // The history as last read, each run replaced by what the stream told of it since
    const shown = $derived(runs.map((run) => live[run.id] ?? run));
    // The stream replays only the latest run of each exercise (ADR-0030)
    const newest = $derived(shown.at(0));
    let visible: VisibleCase[] = $state([]);
    let submitted: string | null = $state(null);
    // Null until the server's copy arrives, which would replace anything typed before
    let source: string | null = $state(null);
    let sending = $state(false);
    let draftState = $state<SaveState>({ kind: "blank" });
    let saver: Autosave | undefined;
    let form: HTMLFormElement;

    // Each failure is told where it happened (spec D36)
    let unread: string | null = $state(null);
    let refusal: string | null = $state(null);
    let historyProblem: string | null = $state(null);
    const draftProblem = $derived(
        draftState.kind === "failed" ? failureText(t, draftState.failure, { 403: "exercise.notOpen", 422: "draft.tooLarge" }) : unread,
    );

    const judged = (run: Run) => run.state !== "waiting" && run.state !== "running";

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
        draftState = state;
        if (state.kind === "failed" && isSignedOut(state.failure)) onSignedOut();
    }

    async function openDraft() {
        const outcome = await draft(space, activity, id);
        if (!outcome.ok && isSignedOut(outcome.failure)) return onSignedOut();
        if (!outcome.ok) unread = failureText(t, outcome.failure, { 403: "exercise.notOpen", 404: "exercise.notFound" });
        // Without the server's copy, from revision 0: a save over the one it holds then shows both (ADR-0038)
        const start: Draft = outcome.ok ? outcome.value : { revision: 0, work: null };
        if (start.work) draftState = { kind: "saved" };
        saver = new Autosave(start, (write) => saveDraft(space, activity, id, write), showDraftState);
        source = sourceOf(start.work);
    }

    function takeSaved() {
        if (saver) source = sourceOf(saver.takeTheirs());
    }

    /** Sends the draft now: before signing out, or before another exercise reads its own (App.svelte) */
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
        // The submitted code is also the draft to find again; the submission does not wait for it
        void saver?.flush();
        const outcome = await submit({ space, activity, exercise: id, work: codeWork(source) });
        sending = false;
        if (!outcome.ok) {
            if (isSignedOut(outcome.failure)) return onSignedOut();
            refusal = failureText(t, outcome.failure, { 403: "exercise.notOpen", 404: "exercise.notFound", 422: "submission.invalid" });
            return;
        }
        // Accepted by the server: shown at once, even if the history cannot be read again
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

<SplitPane label={t("exercise.divider")} hint={t("exercise.dividerHint")}>
    {#snippet start()}
        <section class="statement" aria-labelledby="exercise-title" {@attach scrollable(statement)}>
            <h1 id="exercise-title">{title}</h1>
            <Markdown source={statement} />
        </section>
    {/snippet}
    {#snippet end()}
        <div class="work">
            <form bind:this={form} onsubmit={send}>
                <CodeField
                    {t}
                    label={t("exercise.source", { language: LANGUAGE })}
                    language={LANGUAGE}
                    describedBy="draft-state"
                    bind:source
                    onedit={(typed) => saver?.edit(codeWork(typed))}
                    onsubmit={() => form.requestSubmit()}
                />
                {#if draftProblem}<Alert text={draftProblem} />{/if}
                <div class="actions">
                    <Button variant="primary" type="submit">{t("exercise.submit")}</Button>
                    <span class="shortcut" aria-hidden="true"><kbd>{MODIFIER}</kbd> <kbd>{t("exercise.enterKey")}</kbd></span>
                    <p id="draft-state">{source === null ? "" : saveText(t, draftState)}</p>
                </div>
                {#if refusal}<Alert text={refusal} />{/if}
            </form>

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

            <RunPanel
                {t}
                run={newest}
                build={newest && builds[newest.id]}
                results={(newest && cases[newest.id]) ?? []}
                {visible}
                {submitted}
            />

            {#if shown.length > 0 || historyProblem}
                <section class="history" aria-labelledby="history-title">
                    <h2 id="history-title">{t("exercise.history")}</h2>
                    {#if historyProblem}<Alert text={historyProblem} />{/if}
                    {#if shown.length > 0}
                        <RowList items={shown} key={(run) => run.id} labelledBy="history-title" name="history:{activity}:{id}">
                            {#snippet row(run)}
                                {@const look = runLook(run)}
                                <span class="run" {@attach changed(run.state)}>
                                    <span class="label"><Badge family={look.family} icon={look.icon} label={runLabel(t, run)} /></span>
                                    <time datetime={run.enqueued_at}>{t("exercise.runAt", { at: new Date(run.enqueued_at) })}</time>
                                </span>
                            {/snippet}
                        </RowList>
                    {/if}
                </section>
            {/if}
        </div>
    {/snippet}
</SplitPane>

<style>
    /* A formula never wraps: a long one scrolls here, not the page */
    .statement {
        overflow-x: auto;
    }

    @media (width >= 60rem) {
        .statement {
            max-height: calc(100dvh - 2 * var(--space-4));
            overflow-y: auto;
        }
    }

    .work,
    form,
    .conflict,
    .history {
        display: flex;
        flex-direction: column;
    }

    .work {
        gap: var(--space-4);
    }

    form,
    .conflict,
    .history {
        gap: var(--space-2);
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
</style>
