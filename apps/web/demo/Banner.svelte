<script lang="ts">
    import IconButton from "../src/lib/IconButton.svelte";
    import { server } from "./instance.ts";
    import { createRecords } from "./records.ts";
    import { PASSWORD } from "./server.ts";
    import { browserStorage } from "./storage.ts";

    // Said plainly, or a visitor would read a Pyodide result as the judge's
    const TEXTS = {
        fr: {
            what: `Démo sans serveur : votre code s'exécute dans votre navigateur avec Python 3.14 (Pyodide), pas sur le juge de la plateforme. La classe et ses notes sont fictives. Mot de passe de tous les comptes : ${PASSWORD}. N'entrez jamais le vôtre.`,
            as: "Voir la démo comme",
            colon: " :",
            close: "Fermer la présentation de la démo",
        },
        en: {
            what: `Serverless demo: your code runs in your browser on Python 3.14 (Pyodide), not on the platform's judge. The class and its grades are made up. Every account's password: ${PASSWORD}. Never enter your own.`,
            as: "See the demo as",
            colon: ":",
            close: "Close the demo's introduction",
        },
    };

    // Each of classroom.ts's accounts, by role: instance.ts signs in the one a link names
    const ROLES = [
        { account: "etudiant1", fr: "Étudiant", en: "Student" },
        { account: "auxiliaire1", fr: "Auxiliaire d'enseignement", en: "Teaching assistant" },
        { account: "enseignant1", fr: "Enseignant", en: "Instructor" },
        { account: "coordonnateur1", fr: "Coordonnateur", en: "Coordinator" },
    ];

    let { language }: { language: keyof typeof TEXTS } = $props();
    const text = $derived(TEXTS[language]);

    // Closed for as long as the session lasts, reloads included
    const CLOSED = "banner-closed";
    const records = createRecords(browserStorage());
    let open = $state(records.read(CLOSED) === null);
    server.onSignedOut(() => {
        records.remove(CLOSED);
        open = true;
    });
    function close() {
        records.write(CLOSED, true);
        open = false;
    }
</script>

{#if open}
    <aside>
        <p>{text.what}</p>
        <!-- The visible label is the list's name already, so it is not read twice -->
        <ul aria-label={text.as}>
            <li aria-hidden="true">{text.as}{text.colon}</li>
            {#each ROLES as role (role.account)}
                <li><a href="?as={role.account}">{role[language]}</a> ({role.account})</li>
            {/each}
        </ul>
        <IconButton icon="x" label={text.close} onclick={close} />
    </aside>
{/if}

<style>
    /* Above the page, apart from it: what the demo is, and whose eyes to see it through */
    aside {
        display: grid;
        grid-template-columns: minmax(0, 1fr) auto;
        gap: 0 var(--space-3);
        padding: var(--space-2) var(--space-3);
        border-bottom: var(--border-width) solid var(--border);
        background: var(--info-bg);
        font-size: var(--text-caption);
        line-height: var(--leading-caption);
    }

    aside > :global(button) {
        grid-area: 1 / 2 / span 2;
    }

    p {
        margin: 0;
    }

    ul {
        display: flex;
        flex-wrap: wrap;
        align-items: baseline;
        gap: 0 var(--space-4);
        margin: 0;
        padding: 0;
        list-style: none;
    }

    a {
        display: inline-block;
        padding: var(--space-1) 0;
    }
</style>
