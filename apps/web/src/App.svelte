<script lang="ts">
    import type { Access } from "@pals/contracts/Access";
    import type { CatalogEntry } from "@pals/contracts/CatalogEntry";
    import type { ExerciseEntry } from "@pals/contracts/ExerciseEntry";
    import type { Identity } from "@pals/contracts/Identity";
    import type { Run } from "@pals/contracts/Run";
    import type { SignInOptions } from "@pals/contracts/SignInOptions";
    import type { SpaceEntry } from "@pals/contracts/SpaceEntry";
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
        spaces,
        statement,
        type Failure,
        type Outcome,
    } from "@pals/ui/api";
    import { followRuns } from "@pals/ui/events";
    import { onMount } from "svelte";
    import Activity from "./Activity.svelte";
    import Catalog from "./Catalog.svelte";
    import type ExerciseScreen from "./Exercise.svelte";
    import Home from "./Home.svelte";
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

    type Course = { space: SpaceEntry; entries: CatalogEntry[]; readsResults: boolean };
    // Never null: the catalog opens only what the student may at least read
    type Opened = { id: string; title: string; access: Access; exercises: ExerciseEntry[] };
    // An exercise and a results table are never open together
    type Settled =
        | { kind: "home" }
        | { kind: "catalog"; course: Course }
        | { kind: "activity"; course: Course; activity: Opened }
        | { kind: "results"; course: Course; Screen: typeof ResultsScreen; activity: CatalogEntry; grades: ResultRow[] }
        // A new object on every opening, so the exercise reloads its history even when it is the same one
        | { kind: "exercise"; course: Course; Screen: typeof ExerciseScreen; activity: Opened; exercise: ExerciseEntry; statement: string };
    // Another screen on its way, asked from `from`, which comes back if it cannot be read
    type Screen = Settled | { kind: "opening"; from: Settled; layout: "rows" | "panes" };
    type View =
        | { kind: "loading" }
        // `notice` says why they are asked again when a session ended under them
        | { kind: "sign-in"; options: SignInOptions; notice?: string }
        // The account's spaces could not be read, a failure that may pass
        | { kind: "unavailable"; failure: Failure }
        | { kind: "signed-in"; spaces: SpaceEntry[]; screen: Screen };
    type Crumb = { label: string; to?: Settled };

    // The address names the open course, so a link, a reload and the browser's Back reach it
    const wantedSpace = () => new URLSearchParams(location.search).get("space");
    function addressOf(screen: Settled): URL {
        const address = new URL(location.href);
        if (screen.kind === "home") address.searchParams.delete("space");
        else address.searchParams.set("space", screen.course.space.id);
        return address;
    }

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
        if (view.kind !== "signed-in") return;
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
        view.kind === "signed-in" && (view.screen.kind === "exercise" || (view.screen.kind === "opening" && view.screen.layout === "panes")),
    );

    const crumbs = $derived(view.kind === "signed-in" ? pathTo(view.screen) : []);
    function pathTo(screen: Screen): Crumb[] {
        const home: Crumb = { label: t("home.title"), to: { kind: "home" } };
        if (screen.kind === "home") return [{ label: home.label }];
        if (screen.kind === "opening") {
            // The way back out of a screen too slow to come
            const path = pathTo(screen.from);
            return [...path.slice(0, -1), { label: path[path.length - 1].label, to: screen.from }];
        }
        const { course } = screen;
        const catalog: Crumb = { label: course.space.title, to: { kind: "catalog", course } };
        switch (screen.kind) {
            case "catalog":
                return [home, { label: catalog.label }];
            case "activity":
                return [home, catalog, { label: screen.activity.title }];
            case "results":
                return [home, catalog, { label: t("results.title", { title: screen.activity.title }) }];
            case "exercise":
                return [
                    home,
                    catalog,
                    { label: screen.activity.title, to: { kind: "activity", course, activity: screen.activity } },
                    { label: screen.exercise.title },
                ];
        }
    }

    async function start() {
        view = { kind: "loading" };
        const [listed, chosen] = await Promise.all([spaces(), preferences()]);
        if (!listed.ok) {
            if (!isSignedOut(listed.failure)) {
                view = { kind: "unavailable", failure: listed.failure };
                return;
            }
            const notice = returned && t(returned);
            returned = undefined;
            await askSignIn(notice);
            return;
        }
        // A choice made on another device, so the theme switches once, here
        if (chosen.ok) theme = chosen.value.theme;
        themes.known(theme);
        const home: Settled = { kind: "home" };
        const wanted = wantedSpace();
        view = { kind: "signed-in", spaces: listed.value, screen: wanted === null ? home : { kind: "opening", from: home, layout: "rows" } };
        // Preloaded ahead of the click; opening the screen asks again if this fails
        void loadExercise().catch(() => {});
        if (wanted !== null) await openSpace(wanted);
    }

    async function loadCourse(id: string): Promise<Outcome<Course>> {
        const space = view.kind === "signed-in" ? view.spaces.find((listed) => listed.id === id) : undefined;
        // Not one of the account's, so the API would refuse it too
        if (!space) return { ok: false, failure: { kind: "status", status: 403 } };
        // The API refuses the others anyway; the button only spares them a dead end (ADR-0049)
        const [listed, held] = await Promise.all([catalog(id), capabilities(id)]);
        if (!listed.ok) return listed;
        const readsResults = held.ok && held.value.includes("view_results");
        if (readsResults) void loadResults().catch(() => {});
        return { ok: true, value: { space, entries: listed.value, readsResults } };
    }

    const openSpace = (id: string) =>
        open("rows", () => loadCourse(id), { 403: "catalog.notEnrolled", 404: "catalog.unknownCourse" }, (course) => ({ kind: "catalog", course }));

    // The browser's Back and Forward, between the home page and a course
    function travelled() {
        if (view.kind !== "signed-in") return;
        const wanted = wantedSpace();
        const current = view.screen.kind === "opening" ? view.screen.from : view.screen;
        if (wanted === null) return void back({ kind: "home" });
        if (current.kind !== "home" && current.course.space.id === wanted) return;
        void openSpace(wanted);
    }

    function move(screen: Screen) {
        if (view.kind !== "signed-in") return;
        problem = "";
        view.screen = screen;
        if (screen.kind === "opening") return;
        const address = addressOf(screen);
        if (address.href !== location.href) history.pushState(history.state, "", address);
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
        next: (value: T) => Settled,
    ) {
        if (view.kind !== "signed-in") return;
        const request = ++asked;
        const from = view.screen.kind === "opening" ? view.screen.from : view.screen;
        await shown?.flush();
        const late = setTimeout(() => request === asked && move({ kind: "opening", from, layout }), SHOWN_AFTER_MS);
        const outcome = await load();
        clearTimeout(late);
        if (request !== asked) return;
        if (outcome.ok) return move(next(outcome.value));
        if (isSignedOut(outcome.failure)) return expired();
        // Replaced, not pushed, when the address asked for it (a link, Back), so Back does not ask it again
        history.replaceState(history.state, "", addressOf(from));
        if (view.kind === "signed-in" && view.screen.kind === "opening") move(from);
        problem = failureText(t, outcome.failure, known);
    }

    async function back(screen: Settled) {
        const request = ++asked;
        await shown?.flush();
        if (request === asked) move(screen);
    }

    function openActivity(course: Course, entry: CatalogEntry) {
        const { access } = entry;
        if (access === null) return;
        return open(
            "rows",
            () => exercises(course.space.id, entry.id),
            { 403: "activity.notOpen", 404: "activity.notFound" },
            (list) => ({ kind: "activity", course, activity: { id: entry.id, title: entry.title, access, exercises: list } }),
        );
    }

    const openResults = (course: Course, entry: CatalogEntry) =>
        open(
            "rows",
            () => together(results(course.space.id, entry.id), loadResults()),
            { 403: "results.forbidden", 404: "activity.notFound" },
            ({ data, Screen }) => ({ kind: "results", course, Screen, activity: entry, grades: data }),
        );

    const openExercise = (course: Course, activity: Opened, exercise: ExerciseEntry) =>
        open(
            "panes",
            () => together(statement(course.space.id, activity.id, exercise.id), loadExercise()),
            { 403: "exercise.notOpen", 404: "exercise.notFound" },
            ({ data, Screen }) => ({ kind: "exercise", course, Screen, activity, exercise, statement: data }),
        );

    async function signedIn(identity: Identity) {
        status = t("signIn.greeting", { name: identity.name ?? identity.email ?? identity.subject });
        await start();
    }

    async function leave() {
        // While the session still lets it be saved
        await shown?.flush();
        await themes.flush();
        await signOut();
        // The next person on a shared lab computer starts on the device's theme and on the home page
        theme = "system";
        status = "";
        problem = "";
        asked++;
        history.replaceState(history.state, "", addressOf({ kind: "home" }));
        await askSignIn();
    }

    onMount(start);
</script>

<svelte:window onpopstate={travelled} />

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
        {#if view.kind === "signed-in"}
            <div class="actions">
                <Button variant="ghost" icon={THEME_ICONS[theme]} onclick={cycleTheme}>{t(`theme.${theme}`)}</Button>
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
                <Alert text={failureText(t, view.failure, {})} />
                {#if isTransient(view.failure)}
                    <Button variant="secondary" onclick={start}>{t("course.retry")}</Button>
                {/if}
            </div>
        {:else if view.kind === "signed-in"}
            {#if problem}
                <div class="problem"><Alert text={problem} /></div>
            {/if}
            {@const screen = view.screen}
            <!-- A new object on every move, so the screen fades in and takes clicks from its first frame -->
            {#key screen}
                <div class="screen">
                    {#if screen.kind === "home"}
                        <Home {t} spaces={view.spaces} onOpen={(space) => openSpace(space.id)} />
                    {:else if screen.kind === "catalog"}
                        {@const course = screen.course}
                        <Catalog
                            {t}
                            entries={course.entries}
                            onOpen={(entry) => openActivity(course, entry)}
                            onResults={course.readsResults ? (entry) => openResults(course, entry) : undefined}
                        />
                    {:else if screen.kind === "activity"}
                        <Activity
                            id={screen.activity.id}
                            title={screen.activity.title}
                            exercises={screen.activity.exercises}
                            onOpen={(exercise) => openExercise(screen.course, screen.activity, exercise)}
                        />
                    {:else if screen.kind === "results"}
                        <screen.Screen
                            {t}
                            space={screen.course.space.id}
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
                            space={screen.course.space.id}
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
