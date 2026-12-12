<script lang="ts">
    import type { Identity } from "@pals/contracts/Identity";
    import { signIn } from "@pals/ui/api";
    import { untrack } from "svelte";
    import Alert from "./lib/Alert.svelte";
    import Button from "./lib/Button.svelte";
    import TextField from "./lib/TextField.svelte";
    import type { Translate } from "./lib/i18n.ts";
    import { failureText } from "./lib/messages.ts";

    // `notice`: why the person is asked to sign in again
    let { t, notice, onSignedIn }: { t: Translate; notice?: string; onSignedIn: (identity: Identity) => void } = $props();

    // Past this, the wait is shown; before it, showing it would only flash (Doherty threshold)
    const SHOWN_AFTER_MS = 400;

    // "refused" marks both fields: the directory does not say which one was wrong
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
            problem = { kind: "failed", text: failureText(t, outcome.failure, { 429: "signIn.tooMany", 503: "signIn.directoryDown" }) };
        }
    }
</script>

<section class="sign-in" aria-labelledby="sign-in-title">
    <h1 id="sign-in-title">{t("signIn.title")}</h1>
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
</style>
