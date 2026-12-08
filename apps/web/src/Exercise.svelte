<script lang="ts">
    import type { Draft } from "@log791/contracts/Draft";
    import type { Run } from "@log791/contracts/Run";
    import type { VisibleCase } from "@log791/contracts/VisibleCase";
    import { draft, history, progress, saveDraft, submit, visibleCases } from "@log791/ui/api";
    import { onMount } from "svelte";
    import type { Builds, Cases } from "./lib/cases.ts";
    import { Autosave, type SaveState } from "./lib/draft.ts";
    import type { Translate } from "./lib/i18n.ts";
    import { buildText, caseText, failureText, isSignedOut, runText, saveText } from "./lib/messages.ts";
    import { codeWork, LANGUAGE, sourceOf } from "./lib/work.ts";

    let {
        t,
        say,
        space,
        live,
        builds,
        cases,
        streaming,
        activity,
        id,
        statement,
        onSignedOut,
    }: {
        t: Translate;
        say: (text: string) => void;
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
        statement: string;
        onSignedOut: () => void;
    } = $props();

    const POLL_MS = 1000;

    let runs: Run[] = $state([]);
    // The history as last read, each run replaced by what the stream told of it since
    const shown = $derived(runs.map((run) => live[run.id] ?? run));
    // The newest run's: the stream replays only the latest run of each exercise (ADR-0030)
    const results = $derived(shown.length > 0 ? (cases[shown[0].id] ?? []) : []);
    const build = $derived(shown.length > 0 ? builds[shown[0].id] : undefined);
    // By position (ADR-0008); empty when they cannot be read, and each result then shows only its output
    let visible: VisibleCase[] = $state([]);
    // The run just submitted, whose progress the status line tells
    let followed: string | null = $state(null);
    let source = $state("");
    let sending = $state(false);
    // Read-only until the server's copy arrives, which would replace anything typed before
    let loading = $state(true);
    let draftState: SaveState = $state({ kind: "saved" });
    let saver: Autosave | undefined;

    const judged = (run: Run) => run.state !== "waiting" && run.state !== "running";

    $effect(() => {
        const run = followed === null ? undefined : live[followed];
        if (!run) return;
        say(runText(t, run));
        if (judged(run)) followed = null;
    });

    async function showHistory() {
        const outcome = await history(space, activity, id);
        if (!outcome.ok && isSignedOut(outcome.failure)) return onSignedOut();
        // Emptied on error too: the list of the exercise shown before must not stay under this one
        runs = outcome.ok ? outcome.value : [];
        if (!outcome.ok) {
            const { failure } = outcome;
            say(failure.kind === "status" ? t("exercise.historyUnavailable", { status: failure.status }) : failureText(t, failure));
        }
    }

    async function showCases() {
        const outcome = await visibleCases(space, activity, id);
        if (!outcome.ok && isSignedOut(outcome.failure)) return onSignedOut();
        visible = outcome.ok ? outcome.value : [];
    }

    function showDraftState(state: SaveState) {
        draftState = state;
        if (state.kind === "conflict") return say(t("draft.conflict"));
        if (state.kind !== "failed") return;
        if (!isSignedOut(state.failure)) return say(failureText(t, state.failure, { 403: "exercise.notOpen", 422: "draft.tooLarge" }));
        say(t("submission.sessionExpired"));
        onSignedOut();
    }

    async function openDraft() {
        const outcome = await draft(space, activity, id);
        if (!outcome.ok && isSignedOut(outcome.failure)) return onSignedOut();
        if (!outcome.ok) say(failureText(t, outcome.failure, { 403: "exercise.notOpen", 404: "exercise.notFound" }));
        // Without the server's copy, from revision 0: a save over the one it holds then shows both (ADR-0038)
        const start: Draft = outcome.ok ? outcome.value : { revision: 0, work: null };
        source = sourceOf(start.work);
        saver = new Autosave(start, (write) => saveDraft(space, activity, id, write), showDraftState);
        loading = false;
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
            if (!outcome.ok) return say(failureText(t, outcome.failure));
            say(runText(t, outcome.value));
            if (outcome.value.state !== "waiting" && outcome.value.state !== "running") return;
            await new Promise((resolve) => setTimeout(resolve, POLL_MS));
        }
    }

    async function send(event: SubmitEvent) {
        event.preventDefault();
        sending = true;
        // The submitted code is also the draft to find again; the submission does not wait for it
        void saver?.flush();
        try {
            const outcome = await submit({ space, activity, exercise: id, work: codeWork(source) });
            if (!outcome.ok) {
                if (isSignedOut(outcome.failure)) {
                    say(t("submission.sessionExpired"));
                    return onSignedOut();
                }
                say(failureText(t, outcome.failure, { 403: "exercise.notOpen", 404: "exercise.notFound", 422: "submission.invalid" }));
                return;
            }
            say(t("run.waiting"));
            if (streaming) {
                // The stream tells the rest, in the status line and in the history
                followed = outcome.value.id;
                await showHistory();
            } else {
                await poll(outcome.value.id);
                await showHistory();
            }
        } finally {
            sending = false;
        }
    }

    onMount(() => {
        void showHistory();
        void showCases();
        void openDraft();
        return () => void saver?.close();
    });
</script>

<section>
    <!-- Text, never HTML: the statement comes from untrusted content (ADR-0023) -->
    <pre>{statement}</pre>
    <form onsubmit={send}>
        <label for="source">{t("exercise.source", { language: LANGUAGE })}</label><br />
        <textarea
            id="source"
            rows="15"
            cols="80"
            spellcheck="false"
            required
            readonly={loading}
            aria-describedby="draft-state"
            bind:value={source}
            oninput={(event) => saver?.edit(codeWork(event.currentTarget.value))}
        ></textarea>
        <p id="draft-state">{loading ? "" : saveText(t, draftState)}</p>
        <button disabled={sending}>{t("exercise.submit")}</button>
    </form>

    {#if draftState.kind === "conflict"}
        <!-- Both versions shown, nothing replaced until the student chooses (ADR-0038) -->
        <section aria-labelledby="conflict-title">
            <h3 id="conflict-title">{t("draft.conflictTitle")}</h3>
            <p>{t("draft.conflictHelp")}</p>
            <label for="saved-version">{t("draft.savedVersion")}</label><br />
            <textarea id="saved-version" rows="15" cols="80" spellcheck="false" readonly value={sourceOf(draftState.current.work)}></textarea><br />
            <button type="button" onclick={() => saver?.keepMine()}>{t("draft.keepMine")}</button>
            <button type="button" onclick={takeSaved}>{t("draft.takeSaved")}</button>
        </section>
    {/if}

    {#if build}
        <h3 id="build-title">{t("build.title")}</h3>
        <p>{buildText(t, build.outcome)}</p>
        {#if build.outcome !== "timed-out" && build.diagnostics !== ""}
            <!-- Text, never HTML: the compiler quotes the student's code -->
            <pre aria-labelledby="build-title">{build.diagnostics}</pre>
            {#if build.truncated}
                <p>{t("build.truncated")}</p>
            {/if}
        {/if}
    {/if}

    {#if results.length > 0}
        <h3 id="cases-title">{t("cases.title")}</h3>
        <ul aria-labelledby="cases-title">
            {#each results as result (result.position)}
                <li>
                    {#if result.kind === "test"}
                        {t("case.named", { name: result.name, verdict: caseText(t, result.verdict) })}
                        {#if result.verdict === "failed"}
                            <!-- Text, never HTML: the message quotes the student's values -->
                            <dl>
                                <dt>{t("case.message")}</dt>
                                <dd><pre>{result.message}</pre></dd>
                            </dl>
                        {/if}
                    {:else}
                        {@const declared = visible[result.position]}
                        <!-- The title is optional, and absent from a release published before titles -->
                        {#if declared?.title}
                            {t("case.named", { name: declared.title, verdict: caseText(t, result.verdict) })}
                        {:else}
                            {t("case.numbered", { number: result.position + 1, verdict: caseText(t, result.verdict) })}
                        {/if}
                        <!-- Text, never HTML: the cases come from untrusted content (ADR-0023), the output is the student's -->
                        <dl>
                            {#if declared}
                                <dt>{t("case.input")}</dt>
                                <dd><pre>{declared.input}</pre></dd>
                                <dt>{t("case.expected")}</dt>
                                <dd><pre>{declared.expected}</pre></dd>
                            {/if}
                            <dt>{t("case.actual")}</dt>
                            <dd>
                                {#if result.actual === ""}
                                    <p>{t("case.noOutput")}</p>
                                {:else}
                                    <pre>{result.actual}</pre>
                                {/if}
                                {#if result.truncated}
                                    <p>{t("case.truncated")}</p>
                                {/if}
                            </dd>
                        </dl>
                    {/if}
                </li>
            {/each}
        </ul>
    {/if}

    <h3 id="history-title">{t("exercise.history")}</h3>
    <!-- reversed: the newest run, listed first, carries the highest number -->
    <ol reversed aria-labelledby="history-title">
        {#each shown as run (run.id)}
            <li>{t("exercise.run", { at: new Date(run.enqueued_at), status: runText(t, run) })}</li>
        {/each}
    </ol>
</section>
