<script lang="ts">
    import type { CatalogEntry } from "@log791/contracts/CatalogEntry";
    import type { Identity } from "@log791/contracts/Identity";
    import type { Run } from "@log791/contracts/Run";
    import type { StudentGrade } from "@log791/contracts/StudentGrade";
    import { capabilities, catalog, chooseTheme, exercises, preferences, results, signOut, statement } from "@log791/ui/api";
    import { followRuns } from "@log791/ui/events";
    import type { ThemePreference } from "@log791/contracts/ThemePreference";
    import { onMount } from "svelte";
    import Catalog from "./Catalog.svelte";
    import Exercise from "./Exercise.svelte";
    import Results from "./Results.svelte";
    import SignIn from "./SignIn.svelte";
    import Button from "./lib/Button.svelte";
    import type { IconName } from "./lib/icons.ts";
    import { withBuild, withCase, withRun, type Builds, type Cases } from "./lib/cases.ts";
    import type { Translate } from "./lib/i18n.ts";
    import { failureText, isSignedOut } from "./lib/messages.ts";
    import { nextTheme, showTheme, shownTheme, themeSaver } from "./lib/theme.ts";

    let { t }: { t: Translate } = $props();

    // shortcut: one space picked by the URL, until the API lists a student's spaces (ADR-0012)
    const space = new URLSearchParams(location.search).get("space") ?? "log200-a26";

    let view: "loading" | "sign-in" | "course" = $state("loading");
    let entries: CatalogEntry[] = $state([]);
    let activity: { id: string; title: string; exercises: string[] } | null = $state(null);
    let readsResults = $state(false);
    let graded: { id: string; title: string; grades: StudentGrade[] } | null = $state(null);
    // A new object on every opening, so the exercise reloads its history even when it is the same one
    let exercise: { activity: string; id: string; statement: string } | null = $state(null);
    let shown: { flush(): Promise<void> | undefined } | undefined = $state();
    let status = $state("");
    const say = (text: string) => (status = text);

    const root = document.documentElement.dataset;
    let theme = $state(shownTheme(root));
    $effect(() => showTheme(theme, root));
    // Optimistic (spec D11): shown at once, and the saved one again if the account refuses it
    const themes = themeSaver(chooseTheme, (saved, failure) => {
        theme = saved;
        if (isSignedOut(failure)) view = "sign-in";
        else say(t("theme.notSaved"));
    });
    const THEME_ICONS = { system: "monitor", light: "sun", dark: "moon" } as const satisfies Record<ThemePreference, IconName>;
    function cycleTheme() {
        theme = nextTheme(theme);
        themes.choose(theme);
    }

    // The student's runs as the event stream last told them, by id; one stream per tab (ADR-0008)
    let live: Record<string, Run> = $state({});
    let builds: Builds = $state({});
    let cases: Cases = $state({});
    let streaming = $state(true);
    $effect(() => {
        if (view !== "course") return;
        streaming = true;
        const stream = followRuns({
            onRun: (run) => {
                live[run.id] = run;
                builds = withRun(builds, run);
                cases = withRun(cases, run);
            },
            onBuild: (build) => (builds = withBuild(builds, build)),
            onCase: (result) => (cases = withCase(cases, result)),
            onClosed: () => (streaming = false),
        });
        return () => stream.close();
    });

    async function openCourse() {
        const outcome = await catalog(space);
        if (!outcome.ok) {
            if (isSignedOut(outcome.failure)) view = "sign-in";
            else say(failureText(t, outcome.failure, { 403: "catalog.notEnrolled", 404: "catalog.unknownCourse" }));
            return;
        }
        entries = outcome.value;
        if (entries.length === 0) say(t("catalog.empty"));
        // The API refuses the others anyway: the button only spares them a dead end (ADR-0049)
        const [held, chosen] = await Promise.all([capabilities(space), preferences()]);
        readsResults = held.ok && held.value.includes("view_results");
        // A choice made on another device: the theme switches once, here
        if (chosen.ok) theme = chosen.value.theme;
        themes.known(theme);
        view = "course";
    }

    async function openActivity(entry: CatalogEntry) {
        await shown?.flush();
        const outcome = await exercises(space, entry.id);
        if (!outcome.ok) {
            if (isSignedOut(outcome.failure)) view = "sign-in";
            else say(failureText(t, outcome.failure, { 403: "activity.notOpen", 404: "activity.notFound" }));
            return;
        }
        activity = { id: entry.id, title: entry.title, exercises: outcome.value };
        exercise = null;
        graded = null;
        say("");
    }

    async function openResults(entry: CatalogEntry) {
        await shown?.flush();
        const outcome = await results(space, entry.id);
        if (!outcome.ok) {
            if (isSignedOut(outcome.failure)) view = "sign-in";
            else say(failureText(t, outcome.failure, { 403: "results.forbidden", 404: "activity.notFound" }));
            return;
        }
        graded = { id: entry.id, title: entry.title, grades: outcome.value };
        activity = null;
        exercise = null;
        say("");
    }

    async function openExercise(from: string, id: string) {
        // Saved first: reopening the same exercise must read this draft, not the one before it
        await shown?.flush();
        const outcome = await statement(space, from, id);
        if (!outcome.ok) {
            if (isSignedOut(outcome.failure)) view = "sign-in";
            else say(failureText(t, outcome.failure, { 403: "exercise.notOpen", 404: "exercise.notFound" }));
            return;
        }
        exercise = { activity: from, id, statement: outcome.value };
        say("");
    }

    async function signedIn(identity: Identity) {
        say(t("signIn.greeting", { name: identity.name ?? identity.id }));
        await openCourse();
    }

    async function leave() {
        // While the session still lets it be saved
        await shown?.flush();
        await themes.flush();
        await signOut();
        // The next person on a shared lab computer starts on the device's theme
        theme = "system";
        say("");
        exercise = null;
        activity = null;
        graded = null;
        readsResults = false;
        view = "sign-in";
    }

    onMount(openCourse);
</script>

<div class="shell">
<header class="bar">
    <span class="brand">P.A.L.S.</span>
    {#if view === "course"}
        <div class="actions">
            <Button variant="ghost" icon={THEME_ICONS[theme]} onclick={cycleTheme}>{t(`theme.${theme}`)}</Button>
            <Button variant="ghost" icon="log-out" onclick={leave}>{t("signOut")}</Button>
        </div>
    {/if}
</header>

<main class="work">
    {#if view === "sign-in"}
        <SignIn {t} onSignedIn={signedIn} />
    {:else if view === "course"}
        <section>
            <h2 id="catalog-title">{t("catalog.title")}</h2>
            <Catalog {t} {entries} labelledBy="catalog-title" onOpen={openActivity} onResults={readsResults ? openResults : undefined} />

            {#if activity}
                {@const opened = activity}
                <h3 id="activity-title">{opened.title}</h3>
                <ul aria-labelledby="activity-title">
                    {#each opened.exercises as id (id)}
                        <li><button type="button" onclick={() => openExercise(opened.id, id)}>{id}</button></li>
                    {/each}
                </ul>
            {/if}

            {#if graded}
                <Results {t} {space} activity={graded.id} title={graded.title} grades={graded.grades} />
            {/if}

            {#if exercise}
                {#key exercise}
                    <Exercise
                        bind:this={shown}
                        {t}
                        {say}
                        {space}
                        {live}
                        {builds}
                        {cases}
                        {streaming}
                        activity={exercise.activity}
                        id={exercise.id}
                        statement={exercise.statement}
                        onSignedOut={() => (view = "sign-in")}
                    />
                {/key}
            {/if}
        </section>
    {/if}
</main>

<footer class="status-bar">
    <p role="status">{status}</p>
</footer>
</div>

<style>
    .shell {
        display: grid;
        min-height: 100dvh;
        grid-template-rows: var(--size-header) 1fr auto;
    }

    .bar {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: var(--space-4);
        padding: 0 var(--space-3);
        border-bottom: var(--border-width) solid var(--border);
        background: var(--surface-1);
    }

    .brand {
        font-weight: var(--weight-semibold);
    }

    .actions {
        display: flex;
        gap: var(--space-1);
    }

    .work {
        min-width: 0;
        padding: var(--space-4);
    }

    .status-bar {
        padding: var(--space-1) var(--space-3);
        border-top: var(--border-width) solid var(--border);
        background: var(--surface-2);
        color: var(--text-2);
        font-size: var(--text-caption);
        line-height: var(--leading-caption);
    }

    .status-bar p {
        min-height: 1lh;
        margin: 0;
    }
</style>
