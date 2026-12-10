// The page with no server, as each role sees it, for GitHub Pages: the same components, with the API client
// replaced by demo/. Only this build imports demo/, so none of it reaches production.
import { fileURLToPath } from "node:url";
import { defineConfig, mergeConfig } from "vite";
import base from "./vite.config.js";

const demo = (file) => fileURLToPath(new URL(`demo/${file}`, import.meta.url));

// Each of demo/classroom.ts's accounts, by role: demo/instance.ts signs in the one a link names
const ROLES = [
    { account: "etudiant1", fr: "Étudiant", en: "Student" },
    { account: "auxiliaire1", fr: "Auxiliaire d'enseignement", en: "Teaching assistant" },
    { account: "enseignant1", fr: "Enseignant", en: "Instructor" },
    { account: "coordonnateur1", fr: "Coordonnateur", en: "Coordinator" },
];

const TEXTS = {
    fr: {
        what: "Démo sans serveur : votre code s'exécute dans votre navigateur avec Python 3.14 (Pyodide), pas sur le juge de la plateforme. La classe et ses notes sont fictives. Mot de passe de tous les comptes : log791-dev. N'entrez jamais le vôtre.",
        as: "Voir la démo comme",
    },
    en: {
        what: "Serverless demo: your code runs in your browser on Python 3.14 (Pyodide), not on the platform's judge. The class and its grades are made up. Every account's password: log791-dev. Never enter your own.",
        as: "See the demo as",
    },
};

const role = (language) => (known) => `<li><a href="?as=${known.account}">${known[language]}</a> (${known.account})</li>`;
// The visible label is the list's name already, so it is not read twice
const inLanguage = ([language, { what, as }]) =>
    `<div lang="${language}"><p>${what}</p><ul aria-label="${as}"><li aria-hidden="true">${as} :</li>${ROLES.map(role(language)).join("")}</ul></div>`;

// Said plainly, or a visitor would read a Pyodide result as the judge's
const banner = {
    name: "demo-banner",
    transformIndexHtml: {
        // Before Vite reads the page, so that it bundles the style as the page's own
        order: "pre",
        handler: () => [
            { tag: "link", injectTo: "head", attrs: { rel: "stylesheet", href: "../demo/banner.css" } },
            { tag: "aside", injectTo: "body-prepend", attrs: { class: "demo" }, children: Object.entries(TEXTS).map(inLanguage).join("") },
        ],
    },
};

export default mergeConfig(
    base,
    defineConfig({
        // Relative: the site is served from a subfolder, /pals/demo/
        base: "./",
        plugins: [banner],
        resolve: {
            alias: {
                "@log791/ui/api": demo("api.ts"),
                "@log791/ui/events": demo("events.ts"),
            },
        },
        build: { outDir: "../dist-demo", manifest: false },
        // python.worker.ts imports Pyodide as a module
        worker: { format: "es" },
    }),
);
