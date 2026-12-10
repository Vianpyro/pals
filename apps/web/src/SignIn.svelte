<script lang="ts">
    import type { Identity } from "@log791/contracts/Identity";
    import { signIn } from "@log791/ui/api";
    import Button from "./lib/Button.svelte";
    import Icon from "./lib/Icon.svelte";
    import TextField from "./lib/TextField.svelte";
    import type { Translate } from "./lib/i18n.ts";
    import { failureText } from "./lib/messages.ts";

    let { t, onSignedIn }: { t: Translate; onSignedIn: (identity: Identity) => void } = $props();

    // Past this, the wait is shown; before it, showing it would only flash (Doherty threshold)
    const SHOWN_AFTER_MS = 400;

    // "refused" marks both fields: the directory does not say which one was wrong
    type Problem = { kind: "refused" } | { kind: "failed"; text: string };

    let id = $state("");
    let password = $state("");
    let passwordInput: HTMLInputElement | undefined = $state();
    let pending = $state(false);
    let slow = $state(false);
    let problem = $state<Problem | null>(null);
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
            problem = { kind: "failed", text: failureText(t, outcome.failure, { 503: "signIn.directoryDown" }) };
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
            <p class="problem" id="sign-in-problem" role="alert">
                <Icon name="circle-alert" />
                {problem.kind === "refused" ? t("signIn.refused") : problem.text}
            </p>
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

    h1 {
        margin: 0 0 var(--space-4);
        font-size: var(--text-title);
        font-weight: var(--weight-semibold);
        line-height: var(--leading-title);
        letter-spacing: var(--tracking-title);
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

    .problem {
        display: flex;
        gap: var(--space-2);
        margin: 0;
        color: var(--danger-fg);
    }

    .problem :global(.icon) {
        margin-top: calc((1lh - var(--size-icon)) / 2);
    }
</style>
