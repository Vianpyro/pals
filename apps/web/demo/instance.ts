// The demo's one server, shared by api.ts and events.ts, which the demo's build puts in place of the real client.
import { ACCOUNTS, quiz } from "./classroom.ts";
import { readActivities, readExercises } from "./content.ts";
import { createPython } from "./python.ts";
import { createServer, PASSWORD } from "./server.ts";
import { browserStorage } from "./storage.ts";

const files = import.meta.glob<string>(
    [
        "../../../examples/content/activities/*.toml",
        "../../../examples/content/exercises/*/{exercise.toml,statement.md}",
        "../../../examples/content/exercises/*/assessment/*/*.{in,out,toml}",
    ],
    { query: "?raw", import: "default", eager: true },
);

const python = createPython(
    () => new Worker(new URL("./python.worker.ts", import.meta.url), { type: "module" }),
    // runMs: an exercise's default time limit (packages/content/src/manifest.rs); loadMs: about 12 MB to fetch on a slow network
    { runMs: 10_000, loadMs: 120_000 },
);

// The space .devcontainer/demo.sh opens the examples in, and App.svelte opens by default
export const server = createServer(browserStorage(), { space: "log200-a26", activities: readActivities(files), exercises: readExercises(files), quiz }, python);

// The page's links open it as each role (vite.demo.config.js). Dropped from the address: a reload after signing out must not sign in again.
const address = new URL(location.href);
const account = address.searchParams.get("as");
if (account !== null && ACCOUNTS.has(account)) {
    void server.api.signIn({ id: account, password: PASSWORD });
    address.searchParams.delete("as");
    history.replaceState(null, "", address);
}
