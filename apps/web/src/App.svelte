<script lang="ts">
    import type { Access } from "@pals/contracts/Access";
    import type { CatalogEntry } from "@pals/contracts/CatalogEntry";
    import type { ExerciseEntry } from "@pals/contracts/ExerciseEntry";
    import type { Identity } from "@pals/contracts/Identity";
    import type { Run } from "@pals/contracts/Run";
    import type { SignInOptions } from "@pals/contracts/SignInOptions";
    import type { ResultRow } from "@pals/contracts/ResultRow";
    import type { ThemePreference } from "@pals/contracts/ThemePreference";
    import {
        capabilities,
        catalog,
        chooseTheme,
        exercises,
        preferences,
        results,
        signInOptions,
        signOut,
        statement,
        type Failure,
        type Outcome,
    } from "@pals/ui/api";
    import { followRuns } from "@pals/ui/events";
    import { onMount } from "svelte";
    import Activity from "./Activity.svelte";
    import Catalog from "./Catalog.svelte";
    import type ExerciseScreen from "./Exercise.svelte";
    import type ResultsScreen from "./Results.svelte";
    import SignIn from "./SignIn.svelte";
    import Alert from "./lib/Alert.svelte";
    import Button from "./lib/Button.svelte";
    import Icon from "./lib/Icon.svelte";
    import Skeleton from "./lib/Skeleton.svelte";
    import type { IconName } from "./lib/icons.ts";
    import { withBuild, withCase, withRun, type Builds, type Cases } from "./lib/cases.ts";
    import type { Key, Translate } from "./lib/i18n.ts";
    import { failureText, isSignedOut, isTransient, signInFailure } from "./lib/messages.ts";
    import { nextTheme, showTheme, shownTheme, themeSaver } from "./lib/theme.ts";

    let { t }: { t: Translate } = $props();

    // shortcut: one space picked by the URL, until the API lists a student's spaces (ADR-0012)
    const space = new URLSearchParams(location.search).get("space") ?? "log200-a26";

    // Never null: the catalog opens only what the student may at least read
    type Opened = { id: string; title: string; access: Access; exercises: ExerciseEntry[] };
    // An exercise and a results table are never open together
    type Screen =
        | { kind: "catalog" }
        | { kind: "activity"; activity: Opened }
        | { kind: "results"; Screen: typeof ResultsScreen; activity: CatalogEntry; grades: ResultRow[] }
        // A new object on every opening, so the exercise reloads its history even when it is the same one
        | { kind: "exercise"; Screen: typeof ExerciseScreen; activity: Opened; exercise: ExerciseEntry; statement: string }
        // Another screen on its way, asked from `from`, which comes back if it cannot be read
        | { kind: "opening"; from: Screen; layout: "rows" | "panes" };
    type View =
        | { kind: "loading" }
        // `notice` says why they are asked again when a session ended under them
        | { kind: "sign-in"; options: SignInOptions; notice?: string }
        // The course could not be read, either refused (not enrolled, unknown) or a failure that may pass
        | { kind: "unavailable"; failure: Failure }
        | { kind: "course"; entries: CatalogEntry[]; readsResults: boolean; screen: Screen };
    type Crumb = { label: string; to?: Screen };

    let view = $state<View>({ kind: "loading" });
    // Why the last opening failed, shown above the screen it was asked from
    let problem = $state("");
    let shown: { flush(): Promise<void> | undefined } | undefined = $state();
    // Status that concerns no particular screen; anything else is shown where it happened (spec D36)
    let status = $state("");
    const expired = () => void askSignIn(t("submission.sessionExpired"));

    // Asked with the course, so a student who is signed out waits for one answer, not two
    let offered: Promise<Outcome<SignInOptions>> = signInOptions();
    async function askSignIn(notice?: string) {
        const outcome = await offered;
        if (outcome.ok) {
            view = { kind: "sign-in", options: outcome.value, notice };
        } else {
            offered = signInOptions();
            view = { kind: "unavailable", failure: outcome.failure };
        }
    }

    // Why an OpenID sign-in came back with no session. Said once, then removed from the address
    let returned = signInFailure(location.search);
    if (new URLSearchParams(location.search).has("sign-in")) {
        const address = new URL(location.href);
        address.searchParams.delete("sign-in");
        history.replaceState(history.state, "", address);
    }

    // Past this delay an empty frame of the next screen shows it is coming; sooner, it would only flash
    const SHOWN_AFTER_MS = 150;

    const root = document.documentElement.dataset;
    let theme = $state(shownTheme(root));
    $effect(() => showTheme(theme, root));
    // Optimistic (spec D11). Shown at once, and the saved theme restored if the account refuses it
    const themes = themeSaver(chooseTheme, (saved, failure) => {
        theme = saved;
        if (isSignedOut(failure)) expired();
        else status = t("theme.notSaved");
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

    const fitted = $derived(
        view.kind === "course" && (view.screen.kind === "exercise" || (view.screen.kind === "opening" && view.screen.layout === "panes")),
    );

    const crumbs = $derived(view.kind === "course" ? pathTo(view.screen) : []);
    function pathTo(screen: Screen): Crumb[] {
        const home: Crumb = { label: t("catalog.title"), to: { kind: "catalog" } };
        switch (screen.kind) {
            case "catalog":
                return [{ label: home.label }];
            case "activity":
                return [home, { label: screen.activity.title }];
            case "results":
                return [home, { label: t("results.title", { title: screen.activity.title }) }];
            case "exercise":
                return [home, { label: screen.activity.title, to: { kind: "activity", activity: screen.activity } }, { label: screen.exercise.title }];
            case "opening": {
                // The way back out of a screen too slow to come
                const path = pathTo(screen.from);
                return [...path.slice(0, -1), { label: path[path.length - 1].label, to: screen.from }];
            }
        }
    }

    async function openCourse() {
        view = { kind: "loading" };
        const outcome = await catalog(space);
        if (!outcome.ok) {
            if (!isSignedOut(outcome.failure)) {
                view = { kind: "unavailable", failure: outcome.failure };
                return;
            }
            const notice = returned && t(returned);
            returned = undefined;
            await askSignIn(notice);
            return;
        }
        // The API refuses the others anyway; the button only spares them a dead end (ADR-0049)
        const [held, chosen] = await Promise.all([capabilities(space), preferences()]);
        // A choice made on another device, so the theme switches once, here
        if (chosen.ok) theme = chosen.value.theme;
        themes.known(theme);
        const readsResults = held.ok && held.value.includes("view_results");
        view = { kind: "course", entries: outcome.value, readsResults, screen: { kind: "catalog" } };
        // Preloaded ahead of the click; opening the screen asks again if this fails
        void loadExercise().catch(() => {});
        if (readsResults) void loadResults().catch(() => {});
    }

    function move(screen: Screen) {
        if (view.kind !== "course") return;
        problem = "";
        view.screen = screen;
    }

    // Kept out of the first page's budget (vite's manifest), since it never shows these screens
    const loadExercise = () => import("./Exercise.svelte");
    const loadResults = () => import("./Results.svelte");

    async function together<T, S>(data: Promise<Outcome<T>>, code: Promise<{ default: S }>): Promise<Outcome<{ data: T; Screen: S }>> {
        // Asked at the same time; the API's refusal says more than a file that did not arrive
        const [outcome, module] = await Promise.all([data, code.catch(() => null)]);
        if (!outcome.ok) return outcome;
        return module ? { ok: true, value: { data: outcome.value, Screen: module.default } } : { ok: false, failure: { kind: "unreachable" } };
    }

    // Only the last screen asked for opens, whichever answers last
    let asked = 0;

    // Saved first, because reopening the same exercise must read this draft, not the previous one
    async function open<T>(
        layout: "rows" | "panes",
        load: () => Promise<Outcome<T>>,
        known: Partial<Record<number, Key>>,
        next: (value: T) => Screen,
    ) {
        if (view.kind !== "course") return;
        const request = ++asked;
        const from = view.screen.kind === "opening" ? view.screen.from : view.screen;
        await shown?.flush();
        const late = setTimeout(() => request === asked && move({ kind: "opening", from, layout }), SHOWN_AFTER_MS);
        const outcome = await load();
        clearTimeout(late);
        if (request !== asked) return;
        if (outcome.ok) return move(next(outcome.value));
        if (isSignedOut(outcome.failure)) return expired();
        if (view.kind === "course" && view.screen.kind === "opening") move(from);
        problem = failureText(t, outcome.failure, known);
    }

    async function back(screen: Screen) {
        const request = ++asked;
        await shown?.flush();
        if (request === asked) move(screen);
    }

    function openActivity(entry: CatalogEntry) {
        const { access } = entry;
        if (access === null) return;
        return open(
            "rows",
            () => exercises(space, entry.id),
            { 403: "activity.notOpen", 404: "activity.notFound" },
            (list) => ({ kind: "activity", activity: { id: entry.id, title: entry.title, access, exercises: list } }),
        );
    }

    const openResults = (entry: CatalogEntry) =>
        open(
            "rows",
            () => together(results(space, entry.id), loadResults()),
            { 403: "results.forbidden", 404: "activity.notFound" },
            ({ data, Screen }) => ({ kind: "results", Screen, activity: entry, grades: data }),
        );

    const openExercise = (activity: Opened, exercise: ExerciseEntry) =>
        open(
            "panes",
            () => together(statement(space, activity.id, exercise.id), loadExercise()),
            { 403: "exercise.notOpen", 404: "exercise.notFound" },
            ({ data, Screen }) => ({ kind: "exercise", Screen, activity, exercise, statement: data }),
        );

    async function signedIn(identity: Identity) {
        status = t("signIn.greeting", { name: identity.name ?? identity.email ?? identity.subject });
        await openCourse();
    }

    async function leave() {
        // While the session still lets it be saved
        await shown?.flush();
        await themes.flush();
        await signOut();
        // The next person on a shared lab computer starts on the device's theme
        theme = "system";
        status = "";
        problem = "";
        asked++;
        await askSignIn();
    }

    onMount(openCourse);
</script>

<div class="shell" class:fitted>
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
                                    <button type="button" class="crumb press" onclick={() => back(to)}>{crumb.label}</button>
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
        {:else if view.kind === "unavailable" && !isTransient(view.failure) && !isSignedOut(view.failure)}
            <!-- Refused, so signed in. Another account may be the one this course knows -->
            <div class="actions">
                <Button variant="ghost" icon="log-out" onclick={leave}>{t("signOut")}</Button>
            </div>
        {/if}
    </header>

    <main class="work">
        {#if view.kind === "sign-in"}
            <SignIn {t} options={view.options} notice={view.notice} onSignedIn={signedIn} />
        {:else if view.kind === "loading"}
            <div class="late"><Skeleton label={t("nav.loading")} layout="rows" /></div>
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
            <!-- A new object on every move, so the screen fades in and takes clicks from its first frame -->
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
                            onOpen={(exercise) => openExercise(screen.activity, exercise)}
                        />
                    {:else if screen.kind === "results"}
                        <screen.Screen
                            {t}
                            {space}
                            activity={screen.activity.id}
                            title={screen.activity.title}
                            grades={screen.grades}
                            onSignedOut={expired}
                        />
                    {:else if screen.kind === "opening"}
                        <Skeleton label={t("nav.loading")} layout={screen.layout} />
                    {:else}
                        <screen.Screen
                            bind:this={shown}
                            {t}
                            {space}
                            {live}
                            {builds}
                            {cases}
                            {streaming}
                            activity={screen.activity.id}
                            access={screen.activity.access}
                            id={screen.exercise.id}
                            title={screen.exercise.title}
                            statement={screen.statement}
                            onSignedOut={expired}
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

    /* Where both fit, the exercise fills the window and its panes scroll instead of the page. The container's name
       tells the panes, and this is the only place that decides (spec D56). */
    @media (width >= 60rem) and (height >= 32rem) {
        :global(body):has(.fitted) {
            display: flex;
            flex-direction: column;
            height: 100dvh;
        }

        .fitted {
            flex: 1;
            min-height: 0;
            grid-template-rows: var(--size-header) minmax(0, 1fr) auto;
        }

        .fitted .work {
            display: flex;
            flex-direction: column;
            container: workbench / size;
        }

        .fitted .screen {
            flex: 1;
            min-height: 0;
        }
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

    .path,
    nav {
        flex: 1;
        min-width: 0;
    }

    .brand {
        flex: none;
        font-weight: var(--weight-semibold);
    }

    /* Equal shares, none wider than its text, so where room lacks the longest name is cut first */
    nav ol {
        display: grid;
        grid-auto-columns: minmax(0, max-content);
        grid-auto-flow: column;
        margin: 0;
        padding: 0;
        list-style: none;
    }

    nav li {
        color: var(--text-2);
    }

    /* A block, because an ellipsis does not show in a flex box */
    .crumb {
        display: block;
        min-width: 0;
        padding: 0 var(--space-1);
        border: 0;
        border-radius: var(--radius-xs);
        background: none;
        color: var(--text-2);
        line-height: var(--size-hit);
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

    /* Matches SHOWN_AFTER_MS, for the first load */
    .late {
        animation: screen-in var(--dur-fast) var(--ease-out) 150ms backwards;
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

    /* Narrow screens keep only the icons of the path, the way back and this screen; the text stays in the buttons' names */
    @media (width < 40rem) {
        nav li:not(:nth-last-child(-n + 2)) {
            display: none;
        }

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
