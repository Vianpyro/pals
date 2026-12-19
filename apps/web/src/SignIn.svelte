<script lang="ts">
    import type { Identity } from "@pals/contracts/Identity";
    import type { SignInOptions } from "@pals/contracts/SignInOptions";
    import { openIdStart, signIn } from "@pals/ui/api";
    import { untrack } from "svelte";
    import Alert from "./lib/Alert.svelte";
    import Button from "./lib/Button.svelte";
    import TextField from "./lib/TextField.svelte";
    import type { Translate } from "./lib/i18n.ts";
    import { failureText } from "./lib/messages.ts";

    // `notice` says why the person is asked to sign in again
    let {
        t,
        options,
        notice,
        onSignedIn,
    }: { t: Translate; options: SignInOptions; notice?: string; onSignedIn: (identity: Identity) => void } = $props();

    // Back to this very screen once the provider vouches for them
    const here = location.pathname + location.search;

    // Past this the wait is shown; sooner, it would only flash (Doherty threshold)
    const SHOWN_AFTER_MS = 400;

    // "refused" marks both fields because the directory does not say which one was wrong
    type Problem = { kind: "refused" } | { kind: "failed"; text: string };

    let id = $state("");
    let password = $state("");
    let passwordInput: HTMLInputElement | undefined = $state();
    let pending = $state(false);
    let slow = $state(false);
    let problem = $state<Problem | null>(untrack(() => (notice ? { kind: "failed", text: notice } : null)));
    const refused = $derived(problem?.kind === "refused" ? "sign-in-problem" : undefined);

    async function submit(event: SubmitEvent) {
        event.preventDefault();
        if (pending) return;
        pending = true;
        problem = null;
        const timer = setTimeout(() => (slow = true), SHOWN_AFTER_MS);
        const outcome = await signIn({ id, password });
        clearTimeout(timer);
        pending = false;
        slow = false;
        if (outcome.ok) {
            id = "";
            password = "";
            onSignedIn(outcome.value);
            return;
        }
        if (outcome.failure.kind === "status" && outcome.failure.status === 401) {
            problem = { kind: "refused" };
            password = "";
            passwordInput?.focus();
        } else {
            problem = { kind: "failed", text: failureText(t, outcome.failure, { 403: "signIn.notEnrolled", 429: "signIn.tooMany", 503: "signIn.directoryDown" }) };
        }
    }
</script>

<section class="sign-in" aria-labelledby="sign-in-title">
    <h1 id="sign-in-title">{t("signIn.title")}</h1>
    {#if options.directory}
        <form onsubmit={submit} aria-busy={pending}>
            <TextField label={t("signIn.id")} name="id" autocomplete="username" required bind:value={id} problem={refused} />
            <TextField
                label={t("signIn.password")}
                name="password"
                type="password"
                autocomplete="current-password"
                required
                bind:value={password}
                bind:input={passwordInput}
                problem={refused}
            />
            {#if problem}
                <Alert id="sign-in-problem" text={problem.kind === "refused" ? t("signIn.refused") : problem.text} />
            {/if}
            <Button variant="primary" type="submit">{slow ? t("signIn.pending") : t("signIn.submit")}</Button>
        </form>
    {/if}
    {#if options.openid.length > 0}
        {#if options.directory}
            <p class="or">{t("signIn.or")}</p>
        {/if}
        <div class="providers">
            {#if !options.directory && problem?.kind === "failed"}
                <Alert id="sign-in-problem" text={problem.text} />
            {/if}
            {#each options.openid as provider, index (provider.slug)}
                <!-- One primary per view, the form's button or else the first provider's -->
                <Button variant={options.directory || index > 0 ? "secondary" : "primary"} href={openIdStart(provider.slug, here)}>
                    {t("signIn.with", { label: provider.label })}
                </Button>
            {/each}
        </div>
    {/if}
</section>

<style>
    .sign-in {
        width: min(100%, 20rem);
        margin: 12vh auto 0;
        padding: var(--space-6);
        border: var(--border-width) solid var(--border);
        border-radius: var(--radius-lg);
        background: var(--surface-1);
    }

    form {
        display: flex;
        flex-direction: column;
        gap: var(--space-3);
    }

    form :global(.button) {
        justify-content: center;
        margin-top: var(--space-1);
    }

    .or {
        display: flex;
        align-items: center;
        gap: var(--space-3);
        margin: var(--space-4) 0 var(--space-3);
        color: var(--text-2);
    }

    .or::before,
    .or::after {
        content: "";
        flex: 1;
        border-top: var(--border-width) solid var(--border);
    }

    .providers {
        display: flex;
        flex-direction: column;
        gap: var(--space-3);
    }

    .providers :global(.button) {
        justify-content: center;
    }
</style>
