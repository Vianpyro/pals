<script lang="ts">
    import type { CatalogEntry } from "@log791/contracts/CatalogEntry";
    import type { Identity } from "@log791/contracts/Identity";
    import type { Run } from "@log791/contracts/Run";
    import type { StudentGrade } from "@log791/contracts/StudentGrade";
    import type { ThemePreference } from "@log791/contracts/ThemePreference";
    import {
        capabilities,
        catalog,
        chooseTheme,
        exercises,
        preferences,
        results,
        signOut,
        statement,
        type Failure,
        type Outcome,
    } from "@log791/ui/api";
    import { followRuns } from "@log791/ui/events";
    import { onMount } from "svelte";
    import Activity from "./Activity.svelte";
    import Catalog from "./Catalog.svelte";
    import Exercise from "./Exercise.svelte";
    import Results from "./Results.svelte";
    import SignIn from "./SignIn.svelte";
    import Alert from "./lib/Alert.svelte";
    import Button from "./lib/Button.svelte";
    import Icon from "./lib/Icon.svelte";
    import type { IconName } from "./lib/icons.ts";
    import { withBuild, withCase, withRun, type Builds, type Cases } from "./lib/cases.ts";
    import type { Key, Translate } from "./lib/i18n.ts";
    import { failureText, isSignedOut, isTransient } from "./lib/messages.ts";
    import { nextTheme, showTheme, shownTheme, themeSaver } from "./lib/theme.ts";

    let { t }: { t: Translate } = $props();

    // shortcut: one space picked by the URL, until the API lists a student's spaces (ADR-0012)
    const space = new URLSearchParams(location.search).get("space") ?? "log200-a26";

    type Opened = { id: string; title: string; exercises: string[] };
    // One screen at a time: an exercise and a results table are never open together
    type Screen =
        | { kind: "catalog" }
        | { kind: "activity"; activity: Opened }
        | { kind: "results"; activity: CatalogEntry; grades: StudentGrade[] }
        // A new object on every opening, so the exercise reloads its history even when it is the same one
        | { kind: "exercise"; activity: Opened; id: string; statement: string };
    type View =
        | { kind: "loading" }
        | { kind: "sign-in" }
        // The course could not be read: refused (not enrolled, unknown) or a failure that may pass
        | { kind: "unavailable"; failure: Failure }
        | { kind: "course"; entries: CatalogEntry[]; readsResults: boolean; screen: Screen };
    type Crumb = { label: string; to?: Screen };

    let view: View = $state({ kind: "loading" });
    // Why the last opening failed, shown above the screen it was asked from
    let problem = $state("");
    let shown: { flush(): Promise<void> | undefined } | undefined = $state();
    let status = $state("");
    const say = (text: string) => (status = text);

    const root = document.documentElement.dataset;
    let theme = $state(shownTheme(root));
    $effect(() => showTheme(theme, root));
    // Optimistic (spec D11): shown at once, and the saved one again if the account refuses it
    const themes = themeSaver(chooseTheme, (saved, failure) => {
        theme = saved;
        if (isSignedOut(failure)) view = { kind: "sign-in" };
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
        if (view.kind !== "course") return;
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

    const crumbs = $derived.by((): Crumb[] => {
        if (view.kind !== "course") return [];
        const screen = view.screen;
        const home: Crumb = { label: t("catalog.title"), to: { kind: "catalog" } };
        switch (screen.kind) {
            case "catalog":
                return [{ label: home.label }];
            case "activity":
                return [home, { label: screen.activity.title }];
            case "results":
                return [home, { label: t("results.title", { title: screen.activity.title }) }];
            case "exercise":
                return [home, { label: screen.activity.title, to: { kind: "activity", activity: screen.activity } }, { label: screen.id }];
        }
    });

    async function openCourse() {
        view = { kind: "loading" };
        const outcome = await catalog(space);
        if (!outcome.ok) {
            view = isSignedOut(outcome.failure) ? { kind: "sign-in" } : { kind: "unavailable", failure: outcome.failure };
            return;
        }
        // The API refuses the others anyway: the button only spares them a dead end (ADR-0049)
        const [held, chosen] = await Promise.all([capabilities(space), preferences()]);
        // A choice made on another device: the theme switches once, here
        if (chosen.ok) theme = chosen.value.theme;
        themes.known(theme);
        const readsResults = held.ok && held.value.includes("view_results");
        view = { kind: "course", entries: outcome.value, readsResults, screen: { kind: "catalog" } };
    }

    function move(screen: Screen) {
        if (view.kind !== "course") return;
        problem = "";
        view.screen = screen;
    }

    // Saved first: reopening the same exercise must read this draft, not the one before it
    async function open<T>(load: () => Promise<Outcome<T>>, known: Partial<Record<number, Key>>, next: (value: T) => Screen) {
        await shown?.flush();
        const outcome = await load();
        if (outcome.ok) return move(next(outcome.value));
        if (isSignedOut(outcome.failure)) view = { kind: "sign-in" };
        else problem = failureText(t, outcome.failure, known);
    }

    async function back(screen: Screen) {
        await shown?.flush();
        move(screen);
    }

    const openActivity = (entry: CatalogEntry) =>
        open(
            () => exercises(space, entry.id),
            { 403: "activity.notOpen", 404: "activity.notFound" },
            (list) => ({ kind: "activity", activity: { id: entry.id, title: entry.title, exercises: list } }),
        );

    const openResults = (entry: CatalogEntry) =>
        open(() => results(space, entry.id), { 403: "results.forbidden", 404: "activity.notFound" }, (grades) => ({ kind: "results", activity: entry, grades }));

    const openExercise = (activity: Opened, id: string) =>
        open(
            () => statement(space, activity.id, id),
            { 403: "exercise.notOpen", 404: "exercise.notFound" },
            (text) => ({ kind: "exercise", activity, id, statement: text }),
        );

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
        problem = "";
        view = { kind: "sign-in" };
    }

    onMount(openCourse);
</script>

<div class="shell">
    <header class="bar">
        <div class="path">
            <span class="brand">P.A.L.S.</span>
            {#if crumbs.length > 0}
                <nav aria-label={t("nav.path")}>
                    <ol>
                        {#each crumbs as crumb, index (index)}
                            <li>
                                <Icon name="chevron-right" size="small" />
                                {#if crumb.to}
                                    {@const to = crumb.to}
                                    <button type="button" class="crumb" onclick={() => back(to)}>{crumb.label}</button>
                                {:else}
                                    <span class="crumb" aria-current="page">{crumb.label}</span>
                                {/if}
                            </li>
                        {/each}
                    </ol>
                </nav>
            {/if}
        </div>
        {#if view.kind === "course"}
            <div class="actions">
                <Button variant="ghost" icon={THEME_ICONS[theme]} onclick={cycleTheme}>{t(`theme.${theme}`)}</Button>
                <Button variant="ghost" icon="log-out" onclick={leave}>{t("signOut")}</Button>
            </div>
        {/if}
    </header>

    <main class="work">
        {#if view.kind === "sign-in"}
            <SignIn {t} onSignedIn={signedIn} />
        {:else if view.kind === "unavailable"}
            <div class="unavailable">
                <Alert text={failureText(t, view.failure, { 403: "catalog.notEnrolled", 404: "catalog.unknownCourse" })} />
                {#if isTransient(view.failure)}
                    <Button variant="secondary" onclick={openCourse}>{t("course.retry")}</Button>
                {/if}
            </div>
        {:else if view.kind === "course"}
            {#if problem}
                <div class="problem"><Alert text={problem} /></div>
            {/if}
            {@const screen = view.screen}
            <!-- A new object on every move: the screen fades in, and takes clicks from its first frame -->
            {#key screen}
                <div class="screen">
                    {#if screen.kind === "catalog"}
                        <Catalog
                            {t}
                            entries={view.entries}
                            onOpen={openActivity}
                            onResults={view.readsResults ? openResults : undefined}
                        />
                    {:else if screen.kind === "activity"}
                        <Activity
                            id={screen.activity.id}
                            title={screen.activity.title}
                            exercises={screen.activity.exercises}
                            onOpen={(id) => openExercise(screen.activity, id)}
                        />
                    {:else if screen.kind === "results"}
                        <Results
                            {t}
                            {space}
                            activity={screen.activity.id}
                            title={screen.activity.title}
                            grades={screen.grades}
                            onSignedOut={() => (view = { kind: "sign-in" })}
                        />
                    {:else}
                        <Exercise
                            bind:this={shown}
                            {t}
                            {say}
                            {space}
                            {live}
                            {builds}
                            {cases}
                            {streaming}
                            activity={screen.activity.id}
                            id={screen.id}
                            statement={screen.statement}
                            onSignedOut={() => (view = { kind: "sign-in" })}
                        />
                    {/if}
                </div>
            {/key}
        {/if}
    </main>

    <footer class="status-bar">
        <p role="status">{status}</p>
    </footer>
</div>

<style>
    .shell {
        display: grid;
        grid-template-columns: minmax(0, 1fr);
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

    .path,
    nav ol,
    nav li {
        display: flex;
        align-items: center;
        gap: var(--space-1);
        min-width: 0;
    }

    .brand {
        flex: none;
        font-weight: var(--weight-semibold);
    }

    nav ol {
        margin: 0;
        padding: 0;
        list-style: none;
    }

    nav li {
        color: var(--text-2);
    }

    .crumb {
        display: inline-flex;
        align-items: center;
        min-height: var(--size-hit);
        padding: 0 var(--space-1);
        border: 0;
        border-radius: var(--radius-xs);
        background: none;
        color: var(--text-2);
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
    }

    button.crumb {
        cursor: pointer;
    }

    span.crumb {
        color: var(--text-1);
    }

    @media (hover: hover) and (pointer: fine) {
        button.crumb:hover {
            background: var(--surface-3);
            color: var(--text-1);
        }
    }

    .problem {
        margin-bottom: var(--space-4);
    }

    /* Opacity only, so the new screen is clickable at once; at most 120 ms, reduced motion included */
    .screen {
        animation: screen-in var(--dur-fast) var(--ease-out);
    }

    @keyframes screen-in {
        from {
            opacity: 0;
        }
    }

    .unavailable {
        display: flex;
        flex-direction: column;
        align-items: flex-start;
        gap: var(--space-3);
    }

    .actions {
        display: flex;
        flex: none;
        gap: var(--space-1);
    }

    /* Narrow screens keep the icons; the text stays in the buttons' names */
    @media (width < 40rem) {
        .actions :global(.label) {
            position: absolute;
            width: 1px;
            height: 1px;
            overflow: hidden;
            clip-path: inset(50%);
            white-space: nowrap;
        }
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
