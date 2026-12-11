// The page with no server, as each role sees it, for GitHub Pages: the same components, with the API client
// replaced by demo/. Only this build imports demo/, so none of it reaches production.
import { fileURLToPath } from "node:url";
import { defineConfig, mergeConfig } from "vite";
import base from "./vite.config.js";

const demo = (file) => fileURLToPath(new URL(`demo/${file}`, import.meta.url));

const banner = {
    name: "demo-banner",
    transformIndexHtml: {
        // Before Vite reads the page, so that it bundles the script with the page's own
        order: "pre",
        handler: () => [{ tag: "script", injectTo: "head-prepend", attrs: { type: "module", src: "../demo/banner.ts" } }],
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
